use crate::models::{ImageAttachment, PiStatus};
use crate::storage::expand_tilde;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{oneshot, Mutex};

pub type EventSink = Arc<dyn Fn(&str, Value) + Send + Sync>;

struct ActiveSession {
    child: Child,
    stdin: ChildStdin,
    cwd: String,
    binary: String,
    pid: Option<u32>,
    using_system_prompt: bool,
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>,
    next_id: AtomicU64,
    reader_task: tokio::task::JoinHandle<()>,
    stderr_task: tokio::task::JoinHandle<()>,
}

pub struct PiManager {
    session: Mutex<Option<ActiveSession>>,
    last_error: Arc<Mutex<Option<String>>>,
    cached_version: Mutex<Option<String>>,
    event_sink: EventSink,
}

#[derive(Debug, Clone)]
pub struct DiscoveredPi {
    pub path: String,
    pub path_env: String,
}

/// Discover user's locally installed `pi` binary (never bundled!).
pub fn discover_pi_binary(custom_path: Option<&str>) -> Option<DiscoveredPi> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(custom) = custom_path {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(expand_tilde(trimmed));
            if is_executable_file(&p) {
                return Some(build_discovered(p));
            }
        }
    }

    if let Ok(p) = which::which("pi") {
        candidates.push(p);
    }

    // Check login shell PATH (critical when launched from .desktop GUI entry)
    if let Ok(out) = Command::new("bash")
        .args(["-lc", "command -v pi 2>/dev/null"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                candidates.push(PathBuf::from(s));
            }
        }
    }

    if let Some(home) = dirs::home_dir() {
        // Scan ~/.nvm/versions/node/*/bin/pi sorted newest first
        let nvm_dir = home.join(".nvm/versions/node");
        if let Ok(entries) = std::fs::read_dir(&nvm_dir) {
            let mut versions: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|x| x.path()))
                .collect();
            versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
            for v in versions {
                candidates.push(v.join("bin/pi"));
            }
        }
        // Scan ~/.local/share/fnm/node-versions/*/installation/bin/pi
        let fnm_dir = home.join(".local/share/fnm/node-versions");
        if let Ok(entries) = std::fs::read_dir(&fnm_dir) {
            let mut versions: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|x| x.path()))
                .collect();
            versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
            for v in versions {
                candidates.push(v.join("installation/bin/pi"));
            }
        }
        candidates.push(home.join(".volta/bin/pi"));
        candidates.push(home.join(".local/bin/pi"));
        candidates.push(home.join(".cargo/bin/pi"));
        candidates.push(home.join(".bun/bin/pi"));
        candidates.push(home.join(".npm-global/bin/pi"));
    }

    candidates.push(PathBuf::from("/usr/local/bin/pi"));
    candidates.push(PathBuf::from("/usr/bin/pi"));

    for p in candidates {
        if is_executable_file(&p) {
            return Some(build_discovered(p));
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    true
}

fn build_discovered(bin: PathBuf) -> DiscoveredPi {
    let base_path = std::env::var("PATH").unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    if let Some(parent) = bin.parent() {
        parts.push(parent.to_string_lossy().to_string());
    }
    if let Some(home) = dirs::home_dir() {
        for extra in [
            home.join(".local/bin"),
            home.join(".cargo/bin"),
            home.join(".bun/bin"),
            home.join(".volta/bin"),
        ] {
            parts.push(extra.to_string_lossy().to_string());
        }
    }
    if !base_path.is_empty() {
        parts.push(base_path);
    }
    DiscoveredPi {
        path: bin.to_string_lossy().to_string(),
        path_env: parts.join(":"),
    }
}

pub fn probe_pi_version(discovered: &DiscoveredPi) -> Option<String> {
    let out = Command::new(&discovered.path)
        .arg("--version")
        .env("PATH", &discovered.path_env)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Strict LF (0x0A) JSONL frame reader: never splits on U+2028 or U+2029.
pub async fn read_strict_lf_line<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<Option<String>> {
    buf.clear();
    let n = reader.read_until(b'\n', buf).await?;
    if n == 0 {
        return Ok(None);
    }
    if buf.last() == Some(&b'\n') {
        buf.pop();
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Ok(Some(String::from_utf8_lossy(buf).into_owned()))
}

impl PiManager {
    pub fn new(event_sink: EventSink) -> Self {
        Self {
            session: Mutex::new(None),
            last_error: Arc::new(Mutex::new(None)),
            cached_version: Mutex::new(None),
            event_sink,
        }
    }

    pub async fn status(&self, custom_path: Option<&str>, fallback_cwd: &str) -> PiStatus {
        let discovered = discover_pi_binary(custom_path);
        let version = match (&discovered, self.cached_version.lock().await.clone()) {
            (Some(_), Some(v)) => Some(v),
            (Some(d), None) => {
                let v = probe_pi_version(d);
                if let Some(ref ver) = v {
                    *self.cached_version.lock().await = Some(ver.clone());
                }
                v
            }
            (None, _) => None,
        };
        let last_error = self.last_error.lock().await.clone();
        let guard = self.session.lock().await;
        if let Some(s) = guard.as_ref() {
            PiStatus {
                running: true,
                found: discovered.is_some(),
                binary_path: Some(s.binary.clone()),
                version,
                cwd: s.cwd.clone(),
                pid: s.pid,
                last_error,
                using_system_prompt: s.using_system_prompt,
            }
        } else {
            PiStatus {
                running: false,
                found: discovered.is_some(),
                binary_path: discovered.map(|d| d.path),
                version,
                cwd: fallback_cwd.to_string(),
                pid: None,
                last_error,
                using_system_prompt: false,
            }
        }
    }

    pub async fn start_or_switch(
        &self,
        custom_path: Option<&str>,
        cwd: &str,
        system_prompt_path: Option<&Path>,
        sock_path: &str,
        self_bin: &str,
    ) -> Result<PiStatus, String> {
        let expanded_cwd = expand_tilde(cwd);
        if !Path::new(&expanded_cwd).is_dir() {
            return Err(format!("工作目录不存在: {expanded_cwd}"));
        }

        let discovered = discover_pi_binary(custom_path).ok_or_else(|| {
            "未在本机找到 pi 命令。请先安装 Pi Coding Agent（或到设置中手动指定 pi 可执行文件路径）。".to_string()
        })?;

        self.stop().await;
        *self.last_error.lock().await = None;

        // First attempt with --append-system-prompt when requested
        let want_prompt = system_prompt_path.is_some();
        let mut active = self
            .spawn_rpc(&discovered, &expanded_cwd, system_prompt_path, sock_path, self_bin)
            .await?;

        // Probe briefly for immediate unsupported-flag exit (< 2s) and retry once without flag
        if want_prompt {
            let probe_deadline = Instant::now() + Duration::from_millis(600);
            let mut exited_early = false;
            while Instant::now() < probe_deadline {
                match active.child.try_wait() {
                    Ok(Some(_)) => {
                        exited_early = true;
                        break;
                    }
                    Ok(None) => tokio::time::sleep(Duration::from_millis(60)).await,
                    Err(_) => break,
                }
            }
            if exited_early {
                let err_msg = self.last_error.lock().await.clone().unwrap_or_default();
                if err_msg.contains("append-system-prompt") || err_msg.contains("unknown") || err_msg.contains("Unknown") {
                    active.reader_task.abort();
                    active.stderr_task.abort();
                    *self.last_error.lock().await = None;
                    active = self
                        .spawn_rpc(&discovered, &expanded_cwd, None, sock_path, self_bin)
                        .await?;
                }
            }
        }

        let pid = active.pid;
        let using_sp = active.using_system_prompt;
        let bin = active.binary.clone();
        *self.session.lock().await = Some(active);

        let ver = probe_pi_version(&discovered);
        if let Some(ref v) = ver {
            *self.cached_version.lock().await = Some(v.clone());
        }
        let st = PiStatus {
            running: true,
            found: true,
            binary_path: Some(bin),
            version: ver,
            cwd: expanded_cwd,
            pid,
            last_error: None,
            using_system_prompt: using_sp,
        };
        (self.event_sink)("pi:status", serde_json::to_value(&st).unwrap_or(Value::Null));
        Ok(st)
    }

    async fn spawn_rpc(
        &self,
        discovered: &DiscoveredPi,
        cwd: &str,
        system_prompt_path: Option<&Path>,
        sock_path: &str,
        self_bin: &str,
    ) -> Result<ActiveSession, String> {
        let mut cmd = tokio::process::Command::new(&discovered.path);
        cmd.arg("--mode").arg("rpc");
        if let Some(sp) = system_prompt_path {
            cmd.arg("--append-system-prompt").arg(sp);
        }
        cmd.current_dir(cwd)
            .env("PATH", &discovered.path_env)
            .env("PI_FLOAT_SOCK", sock_path)
            .env("PI_FLOAT_BIN", self_bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 pi 失败 ({}): {e}", discovered.path))?;
        let pid = child.id();
        let stdin = child.stdin.take().ok_or_else(|| "无法打开 pi stdin".to_string())?;
        let stdout = child.stdout.take().ok_or_else(|| "无法打开 pi stdout".to_string())?;
        let stderr = child.stderr.take().ok_or_else(|| "无法打开 pi stderr".to_string())?;

        let pending: Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let pending_reader = Arc::clone(&pending);
        let sink_stdout = Arc::clone(&self.event_sink);
        let reader_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::with_capacity(4096);
            while let Ok(Some(line)) = read_strict_lf_line(&mut reader, &mut buf).await {
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<Value>(&line) {
                    Ok(val) => {
                        if val.get("type").and_then(|v| v.as_str()) == Some("response") {
                            if let Some(id) = val.get("id").and_then(|v| v.as_str()) {
                                if let Some(tx) = pending_reader.lock().await.remove(id) {
                                    let _ = tx.send(val.clone());
                                    continue;
                                }
                            }
                        }
                        sink_stdout("pi:event", val);
                    }
                    Err(err) => {
                        sink_stdout(
                            "pi:stderr",
                            json!({ "line": format!("[invalid jsonl: {err}] {line}") }),
                        );
                    }
                }
            }
            // Fail any orphaned RPC waiters on EOF
            let mut map = pending_reader.lock().await;
            for (_, tx) in map.drain() {
                let _ = tx.send(json!({
                    "type": "response",
                    "success": false,
                    "error": "pi process exited before responding"
                }));
            }
            sink_stdout("pi:event", json!({ "type": "process_exited" }));
        });

        let sink_stderr = Arc::clone(&self.event_sink);
        let err_slot = Arc::clone(&self.last_error);
        let stderr_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            let mut buf = Vec::with_capacity(1024);
            while let Ok(Some(line)) = read_strict_lf_line(&mut reader, &mut buf).await {
                if !line.trim().is_empty() {
                    *err_slot.lock().await = Some(line.clone());
                    sink_stderr("pi:stderr", json!({ "line": line }));
                }
            }
        });

        Ok(ActiveSession {
            child,
            stdin,
            cwd: cwd.to_string(),
            binary: discovered.path.clone(),
            pid,
            using_system_prompt: system_prompt_path.is_some(),
            pending,
            next_id: AtomicU64::new(1),
            reader_task,
            stderr_task,
        })
    }

    pub async fn stop(&self) {
        let existing = self.session.lock().await.take();
        if let Some(mut s) = existing {
            // Orderly shutdown: close stdin and give Pi up to 1.5s to flush & exit
            drop(s.stdin);
            let wait = tokio::time::timeout(Duration::from_millis(1500), s.child.wait()).await;
            if wait.is_err() {
                let _ = s.child.kill().await;
                let _ = s.child.wait().await;
            }
            s.reader_task.abort();
            s.stderr_task.abort();
        }
    }

    pub async fn send_command(&self, mut cmd: Value) -> Result<Value, String> {
        let (id, rx) = {
            let mut guard = self.session.lock().await;
            let s = guard.as_mut().ok_or_else(|| "pi 尚未启动".to_string())?;
            let id = format!("req-{}", s.next_id.fetch_add(1, Ordering::Relaxed));
            cmd.as_object_mut()
                .ok_or_else(|| "RPC 命令必须是 JSON 对象".to_string())?
                .insert("id".to_string(), Value::String(id.clone()));
            let mut line = serde_json::to_vec(&cmd).map_err(|e| format!("序列化命令失败: {e}"))?;
            line.push(b'\n');

            let (tx, rx) = oneshot::channel();
            s.pending.lock().await.insert(id.clone(), tx);

            if let Err(e) = s.stdin.write_all(&line).await {
                s.pending.lock().await.remove(&id);
                return Err(format!("写入 pi stdin 失败: {e}"));
            }
            if let Err(e) = s.stdin.flush().await {
                s.pending.lock().await.remove(&id);
                return Err(format!("刷新 pi stdin 失败: {e}"));
            }
            (id, rx)
        };

        match tokio::time::timeout(Duration::from_secs(90), rx).await {
            Ok(Ok(resp)) => Ok(resp),
            Ok(Err(_)) => Err(format!("pi 响应通道关闭 ({id})")),
            Err(_) => {
                if let Some(s) = self.session.lock().await.as_ref() {
                    s.pending.lock().await.remove(&id);
                }
                Err(format!("等待 pi 响应超时 ({id})"))
            }
        }
    }

    pub async fn send_fire_and_forget(&self, record: Value) -> Result<(), String> {
        let mut guard = self.session.lock().await;
        let s = guard.as_mut().ok_or_else(|| "pi 尚未启动".to_string())?;
        let mut line = serde_json::to_vec(&record).map_err(|e| format!("序列化消息失败: {e}"))?;
        line.push(b'\n');
        s.stdin
            .write_all(&line)
            .await
            .map_err(|e| format!("写入 pi stdin 失败: {e}"))?;
        s.stdin
            .flush()
            .await
            .map_err(|e| format!("刷新 pi stdin 失败: {e}"))?;
        Ok(())
    }

    pub async fn send_prompt(
        &self,
        message: &str,
        images: Vec<ImageAttachment>,
        streaming_behavior: Option<&str>,
    ) -> Result<Value, String> {
        let mut obj = json!({
            "type": "prompt",
            "message": message,
        });
        if !images.is_empty() {
            obj["images"] = serde_json::to_value(images).unwrap_or(json!([]));
        }
        if let Some(behavior) = streaming_behavior {
            obj["streamingBehavior"] = Value::String(behavior.to_string());
        }
        self.send_command(obj).await
    }

    pub async fn run_bash(&self, command: &str, exclude_from_context: bool) -> Result<Value, String> {
        self.send_command(json!({
            "type": "bash",
            "command": command,
            "excludeFromContext": exclude_from_context,
        }))
        .await
    }

    pub async fn abort_all(&self) -> Result<Value, String> {
        let _ = self.send_command(json!({ "type": "clear_queue" })).await;
        let _ = self.send_command(json!({ "type": "abort_bash" })).await;
        self.send_command(json!({ "type": "abort" })).await
    }

    pub async fn new_session(&self) -> Result<Value, String> {
        self.send_command(json!({ "type": "new_session" })).await
    }

    pub async fn compact(&self) -> Result<Value, String> {
        self.send_command(json!({ "type": "compact" })).await
    }

    pub async fn get_state(&self) -> Result<Value, String> {
        self.send_command(json!({ "type": "get_state" })).await
    }

    pub async fn get_commands(&self) -> Result<Value, String> {
        self.send_command(json!({ "type": "get_commands" })).await
    }

    pub async fn get_available_models(&self) -> Result<Value, String> {
        self.send_command(json!({ "type": "get_available_models" })).await
    }

    pub async fn set_model(&self, provider: &str, model_id: &str) -> Result<Value, String> {
        self.send_command(json!({
            "type": "set_model",
            "provider": provider,
            "modelId": model_id,
        }))
        .await
    }

    pub async fn set_thinking_level(&self, level: &str) -> Result<Value, String> {
        self.send_command(json!({
            "type": "set_thinking_level",
            "level": level,
        }))
        .await
    }

    pub async fn respond_extension_ui(&self, id: &str, payload: Value) -> Result<(), String> {
        let mut msg = json!({
            "type": "extension_ui_response",
            "id": id,
        });
        if let (Some(dst), Some(src)) = (msg.as_object_mut(), payload.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
        self.send_fire_and_forget(msg).await
    }

    pub async fn is_running(&self) -> bool {
        self.session.lock().await.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[tokio::test]
    async fn strict_lf_reader_preserves_unicode_separators() {
        let u2028 = '\u{2028}';
        let u2029 = '\u{2029}';
        let payload = format!(
            "{{\"type\":\"message_end\",\"text\":\"a{u2028}b{u2029}c\"}}\r\n{{\"type\":\"agent_settled\"}}\n"
        );
        let mut reader = BufReader::new(Cursor::new(payload.into_bytes()));
        let mut buf = Vec::new();
        let line1 = read_strict_lf_line(&mut reader, &mut buf).await.unwrap().unwrap();
        let parsed1: Value = serde_json::from_str(&line1).unwrap();
        assert_eq!(parsed1["text"].as_str().unwrap(), format!("a{u2028}b{u2029}c"));

        let line2 = read_strict_lf_line(&mut reader, &mut buf).await.unwrap().unwrap();
        let parsed2: Value = serde_json::from_str(&line2).unwrap();
        assert_eq!(parsed2["type"].as_str().unwrap(), "agent_settled");

        let eof = read_strict_lf_line(&mut reader, &mut buf).await.unwrap();
        assert!(eof.is_none());
    }

    #[tokio::test]
    async fn mock_pi_rpc_end_to_end() {
        use std::os::unix::fs::PermissionsExt;
        let script_path = std::env::temp_dir().join(format!("mock-pi-{}.py", uuid::Uuid::new_v4()));
        let mock_py = r#"#!/usr/bin/env python3
import sys, json
if "--version" in sys.argv:
    print("pi-mock 1.0.0")
    sys.exit(0)
for raw in sys.stdin:
    line = raw.strip()
    if not line:
        continue
    msg = json.loads(line)
    mid = msg.get("id")
    t = msg.get("type")
    if t == "get_state":
        print(json.dumps({"id": mid, "type": "response", "command": "get_state", "success": True, "data": {"isStreaming": False, "cwd": "ok"}}), flush=True)
    elif t == "prompt":
        print(json.dumps({"id": mid, "type": "response", "command": "prompt", "success": True, "data": {"disposition": "started"}}), flush=True)
        has_img = len(msg.get("images", [])) > 0
        print(json.dumps({"type": "message_update", "assistantMessageEvent": {"type": "text_delta", "contentIndex": 0, "delta": "img=" + str(has_img)}}), flush=True)
        print(json.dumps({"type": "message_end", "message": {"role": "assistant", "content": [{"type": "text", "text": "done " + str(has_img)}]}}), flush=True)
        print(json.dumps({"type": "agent_settled", "aborted": False}), flush=True)
    elif t == "bash":
        print(json.dumps({"type": "bash_execution_update", "id": mid, "delta": "chunk1\n"}), flush=True)
        print(json.dumps({"id": mid, "type": "response", "command": "bash", "success": True, "data": {"output": "chunk1\n", "exitCode": 0, "cancelled": False, "truncated": False}}), flush=True)
    elif t == "clear_queue":
        print(json.dumps({"id": mid, "type": "response", "command": "clear_queue", "success": True, "data": {"steering": [], "followUp": []}}), flush=True)
    elif t == "abort_bash":
        print(json.dumps({"id": mid, "type": "response", "command": "abort_bash", "success": True}), flush=True)
    elif t == "abort":
        print(json.dumps({"id": mid, "type": "response", "command": "abort", "success": True}), flush=True)
    elif t == "extension_ui_response":
        print(json.dumps({"type": "ext_ack", "id": mid, "confirmed": msg.get("confirmed")}), flush=True)
"#;
        std::fs::write(&script_path, mock_py).unwrap();
        let mut perms = std::fs::metadata(&script_path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script_path, perms).unwrap();

        let events: Arc<Mutex<Vec<(String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
        let events_cb = Arc::clone(&events);
        let sink: EventSink = Arc::new(move |ev, val| {
            let e = Arc::clone(&events_cb);
            let ev_s = ev.to_string();
            tokio::spawn(async move {
                e.lock().await.push((ev_s, val));
            });
        });

        let mgr = PiManager::new(sink);
        let st = mgr
            .start_or_switch(Some(script_path.to_str().unwrap()), "/tmp", None, "/tmp/no.sock", "/bin/true")
            .await
            .unwrap();
        assert!(st.running);
        assert_eq!(st.version.as_deref(), Some("pi-mock 1.0.0"));

        let gs = mgr.get_state().await.unwrap();
        assert_eq!(gs["success"], true);

        let pr = mgr
            .send_prompt("hi", vec![ImageAttachment::png("YWJj".into())], None)
            .await
            .unwrap();
        assert_eq!(pr["data"]["disposition"], "started");

        let br = mgr.run_bash("echo hi", false).await.unwrap();
        assert_eq!(br["data"]["exitCode"], 0);

        mgr.respond_extension_ui("ui-1", json!({"confirmed": true})).await.unwrap();
        tokio::time::sleep(Duration::from_millis(120)).await;

        let captured = events.lock().await;
        assert!(captured.iter().any(|(k, v)| k == "pi:event" && v["type"] == "agent_settled"));
        assert!(captured.iter().any(|(k, v)| k == "pi:event" && v["type"] == "ext_ack" && v["confirmed"] == true));
        assert!(captured.iter().any(|(k, v)| k == "pi:event" && v["assistantMessageEvent"]["delta"] == "img=True"));

        let ab = mgr.abort_all().await.unwrap();
        assert_eq!(ab["success"], true);
        mgr.stop().await;
        assert!(!mgr.is_running().await);

        let _ = std::fs::remove_file(script_path);
    }
}

use crate::models::{
    AnnotationItem, ApprovalDecision, CoordSpace, PendingApprovalPayload, SafetyMode,
    ScreenActionRequest, ShortcutItem, ShortcutKind,
};
use crate::platform::input::{action_target_pixel, execute_action, probe_screen_size};
use crate::platform::screenshot;
use crate::AppState;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

pub fn default_socket_path() -> PathBuf {
    if let Ok(explicit) = std::env::var("PI_FLOAT_SOCK") {
        if !explicit.trim().is_empty() {
            return PathBuf::from(explicit);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("pi-float.sock");
        }
    }
    let uid = std::env::var("UID")
        .ok()
        .or_else(|| {
            std::process::Command::new("id")
                .arg("-u")
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        })
        .unwrap_or_else(|| "user".to_string());
    PathBuf::from(format!("/tmp/pi-float-{uid}.sock"))
}

pub fn spawn_ipc_server(app: AppHandle, sock_path: PathBuf) {
    tauri::async_runtime::spawn(async move {
        let _ = std::fs::remove_file(&sock_path);
        let listener = match UnixListener::bind(&sock_path) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[pi-float] failed to bind IPC socket {:?}: {e}", sock_path);
                return;
            }
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&sock_path, std::fs::Permissions::from_mode(0o600));
        }

        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let app_c = app.clone();
                    tauri::async_runtime::spawn(async move {
                        handle_client(app_c, stream).await;
                    });
                }
                Err(e) => {
                    eprintln!("[pi-float] IPC accept error: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    });
}

async fn handle_client(app: AppHandle, stream: UnixStream) {
    let (rd, mut wr) = stream.into_split();
    let mut reader = BufReader::new(rd);
    let mut line = String::new();
    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
        return;
    }
    let req: Value = match serde_json::from_str(line.trim()) {
        Ok(v) => v,
        Err(e) => {
            let _ = write_json_line(&mut wr, json!({ "ok": false, "error": format!("invalid json: {e}") })).await;
            return;
        }
    };
    let resp = dispatch_ipc_request(&app, req).await;
    let _ = write_json_line(&mut wr, resp).await;
}

async fn write_json_line(wr: &mut tokio::net::unix::OwnedWriteHalf, val: Value) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(&val).unwrap_or_else(|_| b"{\"ok\":false}".to_vec());
    bytes.push(b'\n');
    wr.write_all(&bytes).await?;
    wr.flush().await
}

pub async fn dispatch_ipc_request(app: &AppHandle, req: Value) -> Value {
    let cmd = req.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
    let state = app.state::<AppState>();

    match cmd {
        "ping" => json!({ "ok": true, "app": "pi-float", "version": env!("CARGO_PKG_VERSION") }),
        "toggle" => {
            let mut cfg = state.config.lock().await;
            match crate::window_mgr::toggle_panel(app, &mut cfg) {
                Ok(mode) => {
                    let _ = state.store.save_config(&cfg);
                    json!({ "ok": true, "mode": mode })
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "show" => {
            let mut cfg = state.config.lock().await;
            match crate::window_mgr::set_ui_mode(app, "panel", &mut cfg) {
                Ok(mode) => {
                    let _ = state.store.save_config(&cfg);
                    json!({ "ok": true, "mode": mode })
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "hide" => {
            let mut cfg = state.config.lock().await;
            match crate::window_mgr::set_ui_mode(app, "ball", &mut cfg) {
                Ok(mode) => {
                    let _ = state.store.save_config(&cfg);
                    json!({ "ok": true, "mode": mode })
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "translate" => {
            let mut cfg = state.config.lock().await;
            let _ = crate::window_mgr::set_ui_mode(app, "panel", &mut cfg);
            let _ = state.store.save_config(&cfg);
            let _ = app.emit("action:trigger", json!({ "action": "translate" }));
            json!({ "ok": true })
        }
        "guide" => {
            let mut cfg = state.config.lock().await;
            let _ = crate::window_mgr::set_ui_mode(app, "panel", &mut cfg);
            let _ = state.store.save_config(&cfg);
            let _ = app.emit("action:trigger", json!({ "action": "guide" }));
            json!({ "ok": true })
        }
        "annotate-mode" => match crate::commands::open_snapshot_annotation_internal(app).await {
            Ok(_) => json!({ "ok": true }),
            Err(e) => json!({ "ok": false, "error": e }),
        },
        "annotate" => {
            let raw_items = req.get("items").cloned().unwrap_or(json!([]));
            let items: Vec<AnnotationItem> = match serde_json::from_value(raw_items) {
                Ok(v) => v,
                Err(e) => return json!({ "ok": false, "error": format!("invalid annotations: {e}") }),
            };
            let count = items.len();
            match state.overlay.set_annotations(app, items).await {
                Ok(_) => json!({ "ok": true, "count": count }),
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        "annotate-clear" => match state.overlay.close_overlay(app).await {
            Ok(_) => json!({ "ok": true }),
            Err(e) => json!({ "ok": false, "error": e }),
        },
        "screenshot" => {
            let max_w = req.get("max_width").and_then(|v| v.as_u64()).map(|n| n as u32);
            match tokio::task::spawn_blocking(move || screenshot::capture_screen(max_w)).await {
                Ok(Ok(shot)) => json!({
                    "ok": true,
                    "path": shot.path,
                    "width": shot.width,
                    "height": shot.height,
                    "original_width": shot.original_width,
                    "original_height": shot.original_height,
                    "backend": shot.backend
                }),
                Ok(Err(e)) => json!({ "ok": false, "error": e }),
                Err(e) => json!({ "ok": false, "error": format!("screenshot task failed: {e}") }),
            }
        }
        "input" => {
            let action_val = req.get("action").cloned().unwrap_or(Value::Null);
            let action: ScreenActionRequest = match serde_json::from_value(action_val) {
                Ok(a) => a,
                Err(e) => return json!({ "ok": false, "error": format!("invalid input action: {e}") }),
            };
            handle_gated_input(app, &state, action).await
        }
        "shortcut-list" => {
            let items = state.store.load_shortcuts();
            json!({ "ok": true, "shortcuts": items })
        }
        "shortcut-add" => {
            let raw = req.get("item").cloned().unwrap_or(Value::Null);
            let item: ShortcutItem = match serde_json::from_value(raw) {
                Ok(s) => s,
                Err(e) => return json!({ "ok": false, "error": format!("invalid shortcut: {e}") }),
            };
            match state.store.upsert_shortcut(item) {
                Ok(list) => {
                    let _ = app.emit("shortcuts:changed", &list);
                    json!({ "ok": true, "count": list.len() })
                }
                Err(e) => json!({ "ok": false, "error": e.to_string() }),
            }
        }
        "shortcut-remove" => {
            let id = req.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if id.is_empty() {
                return json!({ "ok": false, "error": "missing id" });
            }
            match state.store.remove_shortcut(id) {
                Ok(list) => {
                    let _ = app.emit("shortcuts:changed", &list);
                    json!({ "ok": true, "count": list.len() })
                }
                Err(e) => json!({ "ok": false, "error": e.to_string() }),
            }
        }
        "stop" => {
            state.approvals.lock().await.cancel_all();
            let _ = state.pi.abort_all().await;
            let _ = app.emit("action:trigger", json!({ "action": "stopped" }));
            json!({ "ok": true })
        }
        other => json!({ "ok": false, "error": format!("unknown cmd: {other}") }),
    }
}

async fn handle_gated_input(app: &AppHandle, state: &AppState, action: ScreenActionRequest) -> Value {
    let mode = state.config.lock().await.safety_mode;
    if mode == SafetyMode::Observe {
        return json!({
            "ok": false,
            "error": "Screen automation is disabled (Observe mode). Switch to Confirm or Auto mode in Pi Float Settings, or use `ctl annotate` to guide the user."
        });
    }

    let (sw, sh) = probe_screen_size();
    let target = action_target_pixel(&action, sw, sh);

    if mode == SafetyMode::Confirm {
        let id = uuid::Uuid::new_v4().to_string();
        let rx = state.approvals.lock().await.register(id.clone());
        if let Some((px, py)) = target {
            state
                .overlay
                .flash_ripple(app, px, py, "#e89b3c", Some(action.summary()))
                .await;
        }
        {
            let mut cfg = state.config.lock().await;
            let _ = crate::window_mgr::set_ui_mode(app, "panel", &mut cfg);
        }
        let payload = PendingApprovalPayload {
            id: id.clone(),
            summary: action.summary(),
            reason: action.reason().to_string(),
            action: action.clone(),
            target_pixel: target,
        };
        let _ = app.emit("approval:request", &payload);

        let decision = match tokio::time::timeout(Duration::from_secs(60), rx).await {
            Ok(Ok(d)) => d,
            _ => {
                let _ = app.emit("approval:resolved", json!({ "id": id, "decision": "timeout" }));
                state.overlay.clear_ripples(app).await;
                return json!({ "ok": false, "error": "Approval timed out after 60s." });
            }
        };
        let _ = app.emit("approval:resolved", json!({ "id": id, "decision": decision }));
        match decision {
            ApprovalDecision::Deny => {
                state.overlay.clear_ripples(app).await;
                return json!({ "ok": false, "error": "User denied the screen action." });
            }
            ApprovalDecision::AllowAuto => {
                let mut cfg = state.config.lock().await;
                cfg.safety_mode = SafetyMode::Auto;
                let _ = state.store.save_config(&cfg);
                let _ = app.emit("config:changed", &*cfg);
            }
            ApprovalDecision::Allow => {}
        }
    }

    if let Some((px, py)) = target {
        state.overlay.flash_ripple(app, px, py, "#2fb380", None).await;
    }

    let exec_res = tokio::task::spawn_blocking(move || execute_action(&action, sw, sh)).await;
    let app_clear = app.clone();
    let overlay_arc = state.overlay.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(550)).await;
        overlay_arc.clear_ripples(&app_clear).await;
    });

    match exec_res {
        Ok(Ok(detail)) => json!({ "ok": true, "detail": detail }),
        Ok(Err(e)) => json!({ "ok": false, "error": e }),
        Err(e) => json!({ "ok": false, "error": format!("input task failed: {e}") }),
    }
}

/// Fast headless CLI client invoked when user or Pi calls `pi-float ctl ...`.
pub fn run_ctl_cli(args: &[String]) -> i32 {
    let payload = match build_ctl_payload(args) {
        Ok(v) => v,
        Err(msg) => {
            eprintln!("{msg}");
            return 2;
        }
    };

    let sock_path = default_socket_path();
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("runtime error: {e}");
            return 1;
        }
    };

    rt.block_on(async move {
        let mut stream = match UnixStream::connect(&sock_path).await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("无法连接 Pi Float 控制接口 ({:?}): {e}。请确认 Pi Float 正在运行。", sock_path);
                return 1;
            }
        };
        let mut raw = serde_json::to_vec(&payload).unwrap_or_default();
        raw.push(b'\n');
        if let Err(e) = stream.write_all(&raw).await {
            eprintln!("发送控制命令失败: {e}");
            return 1;
        }
        let mut reader = BufReader::new(stream);
        let mut resp = String::new();
        match tokio::time::timeout(Duration::from_secs(75), reader.read_line(&mut resp)).await {
            Ok(Ok(n)) if n > 0 => {
                print!("{resp}");
                if let Ok(v) = serde_json::from_str::<Value>(&resp) {
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                        return 0;
                    }
                    return 1;
                }
                0
            }
            _ => {
                eprintln!("等待 Pi Float 响应超时或连接关闭");
                1
            }
        }
    })
}

fn flag_val(args: &[String], key: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == key && i + 1 < args.len() {
            return Some(args[i + 1].clone());
        }
        if let Some(rest) = args[i].strip_prefix(&format!("{key}=")) {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

fn has_flag(args: &[String], key: &str) -> bool {
    args.iter().any(|a| a == key)
}

pub fn build_ctl_payload(args: &[String]) -> Result<Value, String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.is_empty() { &[] } else { &args[1..] };
    match sub {
        "ping" | "toggle" | "show" | "hide" | "translate" | "guide" | "annotate-mode"
        | "annotate-clear" | "shortcut-list" | "stop" => Ok(json!({ "cmd": sub })),
        "screenshot" => {
            let max_width = flag_val(rest, "--max-width").and_then(|s| s.parse::<u32>().ok());
            Ok(json!({ "cmd": "screenshot", "max_width": max_width }))
        }
        "annotate" => {
            let raw = flag_val(rest, "--json")
                .ok_or_else(|| "用法: pi-float ctl annotate --json '[{\"kind\":\"rect\",\"x\":100,\"y\":100,\"w\":200,\"h\":80}]'".to_string())?;
            let items: Value = serde_json::from_str(&raw)
                .map_err(|e| format!("annotate --json 解析失败: {e}"))?;
            Ok(json!({ "cmd": "annotate", "items": items }))
        }
        "input" => {
            let action_name = rest.first().map(|s| s.as_str()).unwrap_or("");
            let reason = flag_val(rest, "--reason").unwrap_or_default();
            let coord_space = match flag_val(rest, "--coord-space").as_deref() {
                Some("pixel") => CoordSpace::Pixel,
                _ => CoordSpace::Norm1000,
            };
            let action = match action_name {
                "click" => ScreenActionRequest::Click {
                    x: flag_val(rest, "--x").and_then(|s| s.parse().ok()).ok_or("缺少 --x")?,
                    y: flag_val(rest, "--y").and_then(|s| s.parse().ok()).ok_or("缺少 --y")?,
                    button: flag_val(rest, "--button").unwrap_or_else(|| "left".into()),
                    double: has_flag(rest, "--double"),
                    coord_space,
                    reason,
                },
                "move" => ScreenActionRequest::Move {
                    x: flag_val(rest, "--x").and_then(|s| s.parse().ok()).ok_or("缺少 --x")?,
                    y: flag_val(rest, "--y").and_then(|s| s.parse().ok()).ok_or("缺少 --y")?,
                    coord_space,
                    reason,
                },
                "drag" => ScreenActionRequest::Drag {
                    x: flag_val(rest, "--x").and_then(|s| s.parse().ok()).ok_or("缺少 --x")?,
                    y: flag_val(rest, "--y").and_then(|s| s.parse().ok()).ok_or("缺少 --y")?,
                    x2: flag_val(rest, "--x2").and_then(|s| s.parse().ok()).ok_or("缺少 --x2")?,
                    y2: flag_val(rest, "--y2").and_then(|s| s.parse().ok()).ok_or("缺少 --y2")?,
                    button: flag_val(rest, "--button").unwrap_or_else(|| "left".into()),
                    coord_space,
                    reason,
                },
                "scroll" => ScreenActionRequest::Scroll {
                    x: flag_val(rest, "--x").and_then(|s| s.parse().ok()),
                    y: flag_val(rest, "--y").and_then(|s| s.parse().ok()),
                    dx: flag_val(rest, "--dx").and_then(|s| s.parse().ok()).unwrap_or(0),
                    dy: flag_val(rest, "--dy").and_then(|s| s.parse().ok()).unwrap_or(-3),
                    coord_space,
                    reason,
                },
                "type" => ScreenActionRequest::TypeText {
                    text: flag_val(rest, "--text").ok_or("缺少 --text")?,
                    reason,
                },
                "key" => ScreenActionRequest::Key {
                    keys: flag_val(rest, "--keys").ok_or("缺少 --keys")?,
                    reason,
                },
                _ => {
                    return Err("用法: pi-float ctl input <click|move|drag|scroll|type|key> ... --reason \"...\"".to_string());
                }
            };
            Ok(json!({ "cmd": "input", "action": action }))
        }
        "shortcut-add" => {
            let name = flag_val(rest, "--name").ok_or("缺少 --name")?;
            let content = flag_val(rest, "--content").ok_or("缺少 --content")?;
            let kind = match flag_val(rest, "--kind").as_deref() {
                Some("shell") => ShortcutKind::Shell,
                _ => ShortcutKind::Prompt,
            };
            let item = ShortcutItem {
                id: flag_val(rest, "--id").unwrap_or_default(),
                name,
                description: flag_val(rest, "--desc").unwrap_or_default(),
                category: flag_val(rest, "--category").unwrap_or_else(|| "AI 常用".into()),
                kind,
                content,
                auto_screenshot: has_flag(rest, "--auto-screenshot"),
                pinned: has_flag(rest, "--pinned"),
                created_by: flag_val(rest, "--created-by").unwrap_or_else(|| "ai".into()),
            };
            Ok(json!({ "cmd": "shortcut-add", "item": item }))
        }
        "shortcut-remove" => {
            let id = flag_val(rest, "--id").ok_or("缺少 --id")?;
            Ok(json!({ "cmd": "shortcut-remove", "id": id }))
        }
        _ => Err(
            "Pi Float 控制命令:\n  pi-float ctl <ping|toggle|show|hide|translate|guide|annotate-mode|annotate|annotate-clear|screenshot|input|shortcut-list|shortcut-add|shortcut-remove|stop>".to_string()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_input_and_shortcut_cli_args() {
        let args: Vec<String> = [
            "input", "click", "--x", "250", "--y", "600", "--button", "right", "--double", "--reason", "Open context menu",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let val = build_ctl_payload(&args).unwrap();
        assert_eq!(val["cmd"], "input");
        assert_eq!(val["action"]["action"], "click");
        assert_eq!(val["action"]["double"], true);
        assert_eq!(val["action"]["button"], "right");

        let sc_args: Vec<String> = [
            "shortcut-add", "--name", "Ports", "--kind", "shell", "--content", "ss -tlnp", "--pinned",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let sc_val = build_ctl_payload(&sc_args).unwrap();
        assert_eq!(sc_val["cmd"], "shortcut-add");
        assert_eq!(sc_val["item"]["kind"], "shell");
        assert_eq!(sc_val["item"]["pinned"], true);
    }

    #[tokio::test]
    async fn unix_socket_roundtrip_smoke() {
        let sock = std::env::temp_dir().join(format!("pi-float-ipc-{}.sock", uuid::Uuid::new_v4()));
        let listener = UnixListener::bind(&sock).unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (rd, mut wr) = stream.into_split();
            let mut reader = BufReader::new(rd);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            let req: Value = serde_json::from_str(line.trim()).unwrap();
            assert_eq!(req["cmd"], "ping");
            write_json_line(&mut wr, json!({ "ok": true, "pong": true })).await.unwrap();
        });

        let mut client = UnixStream::connect(&sock).await.unwrap();
        client.write_all(b"{\"cmd\":\"ping\"}\n").await.unwrap();
        let mut r = BufReader::new(client);
        let mut resp = String::new();
        r.read_line(&mut resp).await.unwrap();
        let v: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["pong"], true);
        server.await.unwrap();
        let _ = std::fs::remove_file(sock);
    }
}

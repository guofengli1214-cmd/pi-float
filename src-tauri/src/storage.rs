use crate::models::{AppConfig, ShortcutItem, ShortcutKind};
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub const SYSTEM_PROMPT_CONTENT: &str = r##"# Pi Float Desktop Companion

You are running inside **Pi Float**, a lightweight Linux floating desktop assistant.
Besides normal coding tools (`read`, `write`, `edit`, `bash`), you can interact with the user's desktop via the `$PI_FLOAT_BIN` helper CLI (already exported in your environment, along with `$PI_FLOAT_SOCK`):

1. **Capture screen** (returns JSON with `path`, `width`, `height`, `backend`):
   ```bash
   "$PI_FLOAT_BIN" ctl screenshot
   ```
   You can then inspect the saved PNG if needed.

2. **Visual desktop annotations** (click-through overlay on the user's screen; coordinates use `norm1000` where `0..1000` spans screen width/height unless `"coord_space":"pixel"` is set):
   ```bash
   "$PI_FLOAT_BIN" ctl annotate --json '[{"kind":"step","x":240,"y":180,"step_num":1,"text":"Click Settings","color":"#e89b3c"},{"kind":"rect","x":210,"y":155,"w":110,"h":55,"color":"#e89b3c"},{"kind":"arrow","x":400,"y":280,"x2":265,"y2":195,"color":"#2fb380"}]'
   "$PI_FLOAT_BIN" ctl annotate-clear
   ```
   Supported `kind` values: `rect` (`x,y,w,h`), `arrow` (`x,y,x2,y2`), `step` (`x,y,step_num,text`), `label` (`x,y,text`), `highlight` (`x,y,w,h`), `ripple` (`x,y`). Always keep callouts concise and clear stale annotations when done.

3. **Screen automation** (safety-gated by the user's mode: `observe` blocks all actions, `confirm` prompts the user before running, `auto` executes immediately — always include `--reason`):
   ```bash
   "$PI_FLOAT_BIN" ctl input click --x 500 --y 500 --button left --reason "Open menu"
   "$PI_FLOAT_BIN" ctl input move --x 500 --y 500 --reason "Hover button"
   "$PI_FLOAT_BIN" ctl input drag --x 200 --y 200 --x2 500 --y2 500 --reason "Drag item"
   "$PI_FLOAT_BIN" ctl input scroll --dy -3 --reason "Scroll down"
   "$PI_FLOAT_BIN" ctl input type --text "hello" --reason "Enter search text"
   "$PI_FLOAT_BIN" ctl input key --keys "ctrl+l" --reason "Focus address bar"
   ```
   Never spam retries if an action is denied or observe mode is active; explain what the user should click instead and use `annotate` to highlight it.

4. **Save reusable quick commands, scripts, or prompts** directly into Pi Float's quick launcher (`Ctrl+K`):
   ```bash
   "$PI_FLOAT_BIN" ctl shortcut-add --name "Clean Docker" --kind shell --category "运维" --desc "Remove unused containers" --content "docker system prune -f" --created-by ai
   "$PI_FLOAT_BIN" ctl shortcut-add --name "Review Diff" --kind prompt --category "开发" --desc "Review staged changes" --content "Please review git diff --staged for bugs and improvements." --created-by ai
   "$PI_FLOAT_BIN" ctl shortcut-list
   ```
   For multi-line scripts, write the script under `~/.config/pi-float/scripts/<name>.sh`, `chmod +x` it, and register a `shell` shortcut executing it.

Keep responses concise, structured, and actionable for a compact floating side panel.
"##;

#[derive(Debug, Clone)]
pub struct Store {
    base_dir: PathBuf,
}

impl Store {
    pub fn default_location() -> Self {
        let dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("pi-float");
        Self::new(dir)
    }

    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn scripts_dir(&self) -> PathBuf {
        self.base_dir.join("scripts")
    }

    pub fn config_path(&self) -> PathBuf {
        self.base_dir.join("config.json")
    }

    pub fn shortcuts_path(&self) -> PathBuf {
        self.base_dir.join("shortcuts.json")
    }

    pub fn system_prompt_path(&self) -> PathBuf {
        self.base_dir.join("system-prompt.md")
    }

    pub fn ensure_dirs(&self) -> Result<(), StorageError> {
        fs::create_dir_all(&self.base_dir)?;
        fs::create_dir_all(self.scripts_dir())?;
        Ok(())
    }

    pub fn ensure_system_prompt(&self) -> Result<PathBuf, StorageError> {
        self.ensure_dirs()?;
        let path = self.system_prompt_path();
        atomic_write_bytes(&path, SYSTEM_PROMPT_CONTENT.as_bytes())?;
        Ok(path)
    }

    pub fn load_config(&self) -> AppConfig {
        match read_json::<AppConfig>(&self.config_path()) {
            Ok(mut cfg) => {
                if cfg.current_cwd.trim().is_empty() {
                    cfg.current_cwd = AppConfig::default().current_cwd;
                }
                cfg.opacity = cfg.opacity.clamp(0.55, 1.0);
                cfg
            }
            Err(_) => {
                let cfg = AppConfig::default();
                let _ = self.save_config(&cfg);
                cfg
            }
        }
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<(), StorageError> {
        self.ensure_dirs()?;
        write_json_atomic(&self.config_path(), config)
    }

    pub fn record_recent_cwd(&self, cfg: &mut AppConfig, cwd: &str) {
        let normalized = expand_tilde(cwd);
        cfg.current_cwd = normalized.clone();
        cfg.recent_cwds.retain(|item| item != &normalized);
        cfg.recent_cwds.insert(0, normalized);
        cfg.recent_cwds.truncate(12);
    }

    pub fn toggle_pinned_cwd(&self, cfg: &mut AppConfig, cwd: &str) {
        let normalized = expand_tilde(cwd);
        if let Some(pos) = cfg.pinned_cwds.iter().position(|x| x == &normalized) {
            cfg.pinned_cwds.remove(pos);
        } else {
            cfg.pinned_cwds.push(normalized);
        }
    }

    pub fn load_shortcuts(&self) -> Vec<ShortcutItem> {
        match read_json::<Vec<ShortcutItem>>(&self.shortcuts_path()) {
            Ok(items) => items,
            Err(_) => {
                let defaults = default_shortcuts();
                let _ = self.save_shortcuts(&defaults);
                defaults
            }
        }
    }

    pub fn save_shortcuts(&self, items: &[ShortcutItem]) -> Result<(), StorageError> {
        self.ensure_dirs()?;
        write_json_atomic(&self.shortcuts_path(), &items)
    }

    pub fn upsert_shortcut(&self, mut item: ShortcutItem) -> Result<Vec<ShortcutItem>, StorageError> {
        if item.id.trim().is_empty() {
            item.id = uuid::Uuid::new_v4().to_string();
        }
        let mut items = self.load_shortcuts();
        if let Some(existing) = items.iter_mut().find(|s| s.id == item.id) {
            *existing = item;
        } else {
            items.insert(0, item);
        }
        self.save_shortcuts(&items)?;
        Ok(items)
    }

    pub fn remove_shortcut(&self, id: &str) -> Result<Vec<ShortcutItem>, StorageError> {
        let mut items = self.load_shortcuts();
        items.retain(|s| s.id != id);
        self.save_shortcuts(&items)?;
        Ok(items)
    }
}

pub fn expand_tilde(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed == "~" {
        return dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| trimmed.to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest).to_string_lossy().to_string();
        }
    }
    trimmed.to_string()
}

pub fn default_shortcuts() -> Vec<ShortcutItem> {
    vec![
        ShortcutItem {
            id: "builtin-translate".to_string(),
            name: "截屏翻译".to_string(),
            description: "自动截取当前屏幕并翻译外文区域".to_string(),
            category: "屏幕助手".to_string(),
            kind: ShortcutKind::Prompt,
            content: "请翻译这张截图中的外文内容，按区域简洁列出中文译文，保留代码与专业术语。".to_string(),
            auto_screenshot: true,
            pinned: true,
            created_by: "builtin".to_string(),
        },
        ShortcutItem {
            id: "builtin-guide".to_string(),
            name: "一步步指导当前页面".to_string(),
            description: "截图分析界面，并在桌面画标注指引第一步".to_string(),
            category: "屏幕助手".to_string(),
            kind: ShortcutKind::Prompt,
            content: "请分析当前屏幕，一步一步指导我完成操作，并用 annotate 在屏幕上标注当前第一步的位置。".to_string(),
            auto_screenshot: true,
            pinned: true,
            created_by: "builtin".to_string(),
        },
        ShortcutItem {
            id: "builtin-sys-ports".to_string(),
            name: "系统与端口速查".to_string(),
            description: "查看内存占用与监听中的 TCP 端口".to_string(),
            category: "运维".to_string(),
            kind: ShortcutKind::Shell,
            content: "free -h && echo '---' && (ss -tlnp 2>/dev/null || netstat -tlnp 2>/dev/null | head -n 20)".to_string(),
            auto_screenshot: false,
            pinned: true,
            created_by: "builtin".to_string(),
        },
        ShortcutItem {
            id: "builtin-git-status".to_string(),
            name: "Git 状态速览".to_string(),
            description: "在当前工作目录查看 git status 与最近提交".to_string(),
            category: "开发".to_string(),
            kind: ShortcutKind::Shell,
            content: "git status -sb && echo '---' && git log -n 5 --oneline".to_string(),
            auto_screenshot: false,
            pinned: false,
            created_by: "builtin".to_string(),
        },
        ShortcutItem {
            id: "builtin-create-shortcut".to_string(),
            name: "让 Pi 创建新快捷指令".to_string(),
            description: "描述需求，让 Pi 帮你写好脚本并注册到快捷面板".to_string(),
            category: "工具".to_string(),
            kind: ShortcutKind::Prompt,
            content: "请帮我创建一个新的快捷指令/脚本，并调用 \"$PI_FLOAT_BIN\" ctl shortcut-add 注册到快捷启动面板。我的需求是：".to_string(),
            auto_screenshot: false,
            pinned: false,
            created_by: "builtin".to_string(),
        },
    ]
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, StorageError> {
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StorageError> {
    let bytes = serde_json::to_vec_pretty(value)?;
    atomic_write_bytes(path, &bytes)
}

fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("file"),
        uuid::Uuid::new_v4()
    ));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> Store {
        let dir = std::env::temp_dir().join(format!("pi-float-test-{}", uuid::Uuid::new_v4()));
        Store::new(dir)
    }

    #[test]
    fn config_roundtrip_and_opacity_clamp() {
        let store = temp_store();
        let mut cfg = store.load_config();
        cfg.opacity = 1.9;
        cfg.theme = "light".to_string();
        store.record_recent_cwd(&mut cfg, "/tmp/demo-a");
        store.record_recent_cwd(&mut cfg, "/tmp/demo-b");
        store.record_recent_cwd(&mut cfg, "/tmp/demo-a");
        store.toggle_pinned_cwd(&mut cfg, "/tmp/demo-a");
        store.save_config(&cfg).unwrap();

        let loaded = store.load_config();
        assert_eq!(loaded.theme, "light");
        assert_eq!(loaded.opacity, 1.0);
        assert_eq!(loaded.current_cwd, "/tmp/demo-a");
        assert_eq!(loaded.recent_cwds[0], "/tmp/demo-a");
        assert_eq!(loaded.recent_cwds[1], "/tmp/demo-b");
        assert_eq!(loaded.pinned_cwds, vec!["/tmp/demo-a".to_string()]);
        let _ = fs::remove_dir_all(store.base_dir());
    }

    #[test]
    fn shortcut_seeding_and_crud() {
        let store = temp_store();
        let initial = store.load_shortcuts();
        assert_eq!(initial.len(), 5);
        assert!(initial.iter().any(|s| s.id == "builtin-translate"));

        let added = store
            .upsert_shortcut(ShortcutItem {
                id: String::new(),
                name: "Test Cmd".to_string(),
                description: "desc".to_string(),
                category: "测试".to_string(),
                kind: ShortcutKind::Shell,
                content: "echo hi".to_string(),
                auto_screenshot: false,
                pinned: false,
                created_by: "ai".to_string(),
            })
            .unwrap();
        assert_eq!(added.len(), 6);
        let new_id = added[0].id.clone();
        assert!(!new_id.is_empty());

        let removed = store.remove_shortcut(&new_id).unwrap();
        assert_eq!(removed.len(), 5);
        let _ = fs::remove_dir_all(store.base_dir());
    }

    #[test]
    fn system_prompt_written() {
        let store = temp_store();
        let p = store.ensure_system_prompt().unwrap();
        let text = fs::read_to_string(p).unwrap();
        assert!(text.contains("ctl annotate"));
        assert!(text.contains("ctl shortcut-add"));
        let _ = fs::remove_dir_all(store.base_dir());
    }
}

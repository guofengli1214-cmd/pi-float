use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::sync::oneshot;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SafetyMode {
    Observe,
    #[default]
    Confirm,
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub toggle: String,
    pub translate: String,
    pub annotate: String,
    pub guide: String,
    pub stop: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            toggle: "Alt+Space".to_string(),
            translate: "Ctrl+Shift+T".to_string(),
            annotate: "Ctrl+Shift+A".to_string(),
            guide: "Ctrl+Shift+G".to_string(),
            stop: "Ctrl+Shift+Escape".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub pi_path: Option<String>,
    pub current_cwd: String,
    pub recent_cwds: Vec<String>,
    pub pinned_cwds: Vec<String>,
    pub safety_mode: SafetyMode,
    pub theme: String,
    pub opacity: f64,
    pub always_on_top: bool,
    pub inject_system_prompt: bool,
    pub translate_prompt: String,
    pub guide_prompt: String,
    pub hotkeys: HotkeyConfig,
    pub ball_x: Option<i32>,
    pub ball_y: Option<i32>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let home = dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| ".".to_string());
        Self {
            pi_path: None,
            current_cwd: home.clone(),
            recent_cwds: vec![home],
            pinned_cwds: Vec::new(),
            safety_mode: SafetyMode::Confirm,
            theme: "dark".to_string(),
            opacity: 0.96,
            always_on_top: true,
            inject_system_prompt: true,
            translate_prompt: "请识别这张截图中的外文内容，按页面区域逐条翻译成自然简洁的中文，保留代码/命令/按键/专业术语原样。如有报错或警告，在末尾补充一句原因与处理建议。".to_string(),
            guide_prompt: "请分析当前屏幕截图，告诉我现在界面处于什么状态，并给出清晰的一步一步操作指导。每次重点讲清楚「当前这一步」该点哪里或执行什么命令；如适合在屏幕上可视化指引，请调用 \"$PI_FLOAT_BIN\" ctl annotate --json '[...]' 在屏幕上画框/箭头/序号标注。需要执行鼠标键盘操作时请先说明原因。".to_string(),
            hotkeys: HotkeyConfig::default(),
            ball_x: None,
            ball_y: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutKind {
    Prompt,
    Shell,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_category")]
    pub category: String,
    pub kind: ShortcutKind,
    pub content: String,
    #[serde(default)]
    pub auto_screenshot: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default = "default_created_by")]
    pub created_by: String,
}

fn default_category() -> String {
    "常用".to_string()
}

fn default_created_by() -> String {
    "user".to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CoordSpace {
    #[default]
    Norm1000,
    Pixel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationKind {
    Rect,
    Arrow,
    Step,
    Label,
    Highlight,
    Ripple,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnnotationItem {
    #[serde(default = "gen_id")]
    pub id: String,
    pub kind: AnnotationKind,
    #[serde(default)]
    pub coord_space: CoordSpace,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub x2: Option<f64>,
    #[serde(default)]
    pub y2: Option<f64>,
    #[serde(default)]
    pub w: Option<f64>,
    #[serde(default)]
    pub h: Option<f64>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub step_num: Option<u32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub stroke_width: Option<f64>,
}

fn gen_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OverlayMode {
    #[default]
    Hidden,
    ClickThrough,
    InteractiveDesktop,
    InteractiveSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OverlayState {
    pub mode: OverlayMode,
    pub snapshot_data_url: Option<String>,
    pub snapshot_width: Option<u32>,
    pub snapshot_height: Option<u32>,
    pub annotations: Vec<AnnotationItem>,
    pub user_drawings_json: Option<String>,
    pub screen_width: u32,
    pub screen_height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ScreenActionRequest {
    Click {
        x: f64,
        y: f64,
        #[serde(default = "default_mouse_button")]
        button: String,
        #[serde(default)]
        double: bool,
        #[serde(default)]
        coord_space: CoordSpace,
        #[serde(default)]
        reason: String,
    },
    Move {
        x: f64,
        y: f64,
        #[serde(default)]
        coord_space: CoordSpace,
        #[serde(default)]
        reason: String,
    },
    Drag {
        x: f64,
        y: f64,
        x2: f64,
        y2: f64,
        #[serde(default = "default_mouse_button")]
        button: String,
        #[serde(default)]
        coord_space: CoordSpace,
        #[serde(default)]
        reason: String,
    },
    Scroll {
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        #[serde(default)]
        dx: i32,
        #[serde(default)]
        dy: i32,
        #[serde(default)]
        coord_space: CoordSpace,
        #[serde(default)]
        reason: String,
    },
    TypeText {
        text: String,
        #[serde(default)]
        reason: String,
    },
    Key {
        keys: String,
        #[serde(default)]
        reason: String,
    },
}

impl ScreenActionRequest {
    pub fn reason(&self) -> &str {
        match self {
            Self::Click { reason, .. }
            | Self::Move { reason, .. }
            | Self::Drag { reason, .. }
            | Self::Scroll { reason, .. }
            | Self::TypeText { reason, .. }
            | Self::Key { reason, .. } => reason,
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Click {
                x,
                y,
                button,
                double,
                coord_space,
                ..
            } => {
                let kind = if *double { "双击" } else { "点击" };
                let unit = match coord_space {
                    CoordSpace::Norm1000 => "‰",
                    CoordSpace::Pixel => "px",
                };
                format!("{kind}{button} ({x:.0}{unit}, {y:.0}{unit})")
            }
            Self::Move { x, y, coord_space, .. } => {
                let unit = match coord_space {
                    CoordSpace::Norm1000 => "‰",
                    CoordSpace::Pixel => "px",
                };
                format!("移动光标至 ({x:.0}{unit}, {y:.0}{unit})")
            }
            Self::Drag { x, y, x2, y2, .. } => {
                format!("拖拽 ({x:.0}, {y:.0}) → ({x2:.0}, {y2:.0})")
            }
            Self::Scroll { dx, dy, .. } => format!("滚轮 dx={dx}, dy={dy}"),
            Self::TypeText { text, .. } => {
                let preview: String = text.chars().take(48).collect();
                format!("输入文本: \"{preview}\"")
            }
            Self::Key { keys, .. } => format!("快捷键: {keys}"),
        }
    }
}

fn default_mouse_button() -> String {
    "left".to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Allow,
    Deny,
    AllowAuto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingApprovalPayload {
    pub id: String,
    pub summary: String,
    pub reason: String,
    pub action: ScreenActionRequest,
    pub target_pixel: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAttachment {
    #[serde(rename = "type")]
    pub kind: String,
    pub data: String,
    #[serde(rename = "mimeType")]
    pub mime_type: String,
}

impl ImageAttachment {
    pub fn png(base64_data: String) -> Self {
        Self {
            kind: "image".to_string(),
            data: base64_data,
            mime_type: "image/png".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenshotResult {
    pub path: String,
    pub base64_png: String,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    pub backend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PiStatus {
    pub running: bool,
    pub found: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub cwd: String,
    pub pid: Option<u32>,
    pub last_error: Option<String>,
    pub using_system_prompt: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvDiagnostics {
    pub display_server: String,
    pub desktop_env: String,
    pub pi_found: bool,
    pub pi_path: Option<String>,
    pub pi_version: Option<String>,
    pub screenshot_backend: Option<String>,
    pub screenshot_hint: Option<String>,
    pub input_backend: Option<String>,
    pub input_hint: Option<String>,
    pub wayland_shortcut_note: Option<String>,
    pub ipc_socket_path: String,
    pub binary_path: String,
    pub config_dir: String,
    pub screen_width: u32,
    pub screen_height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnnotatedSubmitPayload {
    pub base64_png: String,
    pub action: String, // "attach" | "translate" | "guide"
    pub note: Option<String>,
    pub width: u32,
    pub height: u32,
}

#[derive(Default)]
pub struct ApprovalHub {
    waiters: HashMap<String, oneshot::Sender<ApprovalDecision>>,
}

impl ApprovalHub {
    pub fn register(&mut self, id: String) -> oneshot::Receiver<ApprovalDecision> {
        let (tx, rx) = oneshot::channel();
        self.waiters.insert(id, tx);
        rx
    }

    pub fn resolve(&mut self, id: &str, decision: ApprovalDecision) -> bool {
        if let Some(tx) = self.waiters.remove(id) {
            tx.send(decision).is_ok()
        } else {
            false
        }
    }

    pub fn cancel_all(&mut self) {
        for (_, tx) in self.waiters.drain() {
            let _ = tx.send(ApprovalDecision::Deny);
        }
    }
}

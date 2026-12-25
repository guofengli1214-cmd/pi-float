use crate::models::{AnnotationItem, OverlayMode, OverlayState};
use crate::platform::input::probe_screen_size;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::Mutex;

pub const OVERLAY_LABEL: &str = "overlay";

#[derive(Default)]
pub struct OverlayManager {
    state: Arc<Mutex<OverlayState>>,
}

impl OverlayManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn get_state(&self) -> OverlayState {
        self.state.lock().await.clone()
    }

    pub async fn open_overlay(
        &self,
        app: &AppHandle,
        mode: OverlayMode,
        snapshot_data_url: Option<String>,
        snapshot_size: Option<(u32, u32)>,
        annotations: Option<Vec<AnnotationItem>>,
    ) -> Result<OverlayState, String> {
        let (sw, sh) = probe_screen_size();
        let next = {
            let mut guard = self.state.lock().await;
            guard.mode = mode;
            guard.screen_width = sw;
            guard.screen_height = sh;
            if let Some(anns) = annotations {
                guard.annotations = anns;
            }
            if matches!(mode, OverlayMode::InteractiveSnapshot) {
                guard.snapshot_data_url = snapshot_data_url;
                if let Some((w, h)) = snapshot_size {
                    guard.snapshot_width = Some(w);
                    guard.snapshot_height = Some(h);
                }
            } else if matches!(mode, OverlayMode::InteractiveDesktop | OverlayMode::ClickThrough) {
                guard.snapshot_data_url = None;
                guard.snapshot_width = None;
                guard.snapshot_height = None;
            }
            guard.clone()
        };

        ensure_overlay_window(app, mode)?;
        let _ = app.emit("overlay:state", &next);
        let _ = app.emit("overlay:summary", serde_json::json!({
            "active": next.mode != OverlayMode::Hidden,
            "mode": next.mode,
            "count": next.annotations.len(),
            "has_drawings": next.user_drawings_json.as_ref().map(|s| s.len() > 4).unwrap_or(false),
        }));
        Ok(next)
    }

    pub async fn set_clickthrough(&self, app: &AppHandle, clickthrough: bool, drawings_json: Option<String>) -> Result<OverlayState, String> {
        let next = {
            let mut guard = self.state.lock().await;
            guard.mode = if clickthrough {
                OverlayMode::ClickThrough
            } else {
                OverlayMode::InteractiveDesktop
            };
            if let Some(d) = drawings_json {
                guard.user_drawings_json = Some(d);
            }
            guard.snapshot_data_url = None;
            guard.clone()
        };

        if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
            win.set_ignore_cursor_events(clickthrough)
                .map_err(|e| format!("设置鼠标穿透失败: {e}"))?;
            if !clickthrough {
                win.set_focus().ok();
            }
        } else {
            ensure_overlay_window(app, next.mode)?;
        }

        let _ = app.emit("overlay:state", &next);
        let _ = app.emit("overlay:summary", serde_json::json!({
            "active": true,
            "mode": next.mode,
            "count": next.annotations.len(),
            "has_drawings": next.user_drawings_json.as_ref().map(|s| s.len() > 4).unwrap_or(false),
        }));
        Ok(next)
    }

    pub async fn set_annotations(&self, app: &AppHandle, items: Vec<AnnotationItem>) -> Result<OverlayState, String> {
        if items.is_empty() {
            let keep_drawings = self
                .state
                .lock()
                .await
                .user_drawings_json
                .as_ref()
                .map(|s| s.len() > 4)
                .unwrap_or(false);
            if !keep_drawings {
                return self.close_overlay(app).await;
            }
        }
        let mode = {
            let mut guard = self.state.lock().await;
            guard.annotations = items;
            if guard.mode == OverlayMode::Hidden {
                guard.mode = OverlayMode::ClickThrough;
            }
            guard.mode
        };
        let next = self.state.lock().await.clone();
        ensure_overlay_window(app, mode)?;
        if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
            let _ = win.set_ignore_cursor_events(mode == OverlayMode::ClickThrough);
        }
        let _ = app.emit("overlay:state", &next);
        let _ = app.emit("overlay:summary", serde_json::json!({
            "active": true,
            "mode": next.mode,
            "count": next.annotations.len(),
            "has_drawings": next.user_drawings_json.as_ref().map(|s| s.len() > 4).unwrap_or(false),
        }));
        Ok(next)
    }

    pub async fn flash_ripple(&self, app: &AppHandle, x: i32, y: i32, color: &str, label: Option<String>) {
        let (sw, sh) = probe_screen_size();
        let ripple = AnnotationItem {
            id: format!("ripple-{}", uuid::Uuid::new_v4()),
            kind: crate::models::AnnotationKind::Ripple,
            coord_space: crate::models::CoordSpace::Pixel,
            x: x as f64,
            y: y as f64,
            x2: None,
            y2: None,
            w: None,
            h: None,
            text: label,
            step_num: None,
            color: Some(color.to_string()),
            stroke_width: Some(3.0),
        };
        let next = {
            let mut guard = self.state.lock().await;
            guard.screen_width = sw;
            guard.screen_height = sh;
            guard.annotations.retain(|a| !matches!(a.kind, crate::models::AnnotationKind::Ripple));
            guard.annotations.push(ripple.clone());
            if guard.mode == OverlayMode::Hidden {
                guard.mode = OverlayMode::ClickThrough;
            }
            guard.clone()
        };
        let _ = ensure_overlay_window(app, next.mode);
        let _ = app.emit("overlay:state", &next);
    }

    pub async fn clear_ripples(&self, app: &AppHandle) {
        let (should_close, next) = {
            let mut guard = self.state.lock().await;
            guard.annotations.retain(|a| !matches!(a.kind, crate::models::AnnotationKind::Ripple));
            let has_drawings = guard.user_drawings_json.as_ref().map(|s| s.len() > 4).unwrap_or(false);
            let close = guard.annotations.is_empty() && !has_drawings && guard.mode == OverlayMode::ClickThrough;
            (close, guard.clone())
        };
        if should_close {
            let _ = self.close_overlay(app).await;
        } else {
            let _ = app.emit("overlay:state", &next);
        }
    }

    pub async fn close_overlay(&self, app: &AppHandle) -> Result<OverlayState, String> {
        let next = {
            let mut guard = self.state.lock().await;
            guard.mode = OverlayMode::Hidden;
            guard.snapshot_data_url = None;
            guard.snapshot_width = None;
            guard.snapshot_height = None;
            guard.annotations.clear();
            guard.user_drawings_json = None;
            guard.clone()
        };
        // Destroy overlay window completely to reclaim WebKitGTK memory when idle!
        if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
            let _ = win.close();
        }
        let _ = app.emit("overlay:summary", serde_json::json!({
            "active": false,
            "mode": "hidden",
            "count": 0,
            "has_drawings": false,
        }));
        Ok(next)
    }

    pub async fn clear_and_close_preserve_none(&self, app: &AppHandle) -> Result<(), String> {
        self.close_overlay(app).await.map(|_| ())
    }
}

fn ensure_overlay_window(app: &AppHandle, mode: OverlayMode) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        let ignore = mode == OverlayMode::ClickThrough;
        let _ = win.set_ignore_cursor_events(ignore);
        let _ = win.set_always_on_top(true);
        let _ = win.show();
        if !ignore {
            let _ = win.set_focus();
        }
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(app, OVERLAY_LABEL, WebviewUrl::App("overlay.html".into()))
        .title("Pi Float Overlay")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .fullscreen(true)
        .resizable(false)
        .focused(mode != OverlayMode::ClickThrough)
        .build()
        .map_err(|e| format!("创建透明标注层窗口失败: {e}"))?;

    if mode == OverlayMode::ClickThrough {
        let _ = win.set_ignore_cursor_events(true);
    }
    Ok(())
}

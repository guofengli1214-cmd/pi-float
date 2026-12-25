use crate::models::AppConfig;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewWindow};

pub const BALL_W: f64 = 68.0;
pub const BALL_H: f64 = 68.0;
pub const PANEL_W: f64 = 436.0;
pub const PANEL_H: f64 = 650.0;

pub fn get_main(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

pub fn set_ui_mode(app: &AppHandle, mode: &str, cfg: &mut AppConfig) -> Result<String, String> {
    let win = get_main(app).ok_or_else(|| "主窗口不存在".to_string())?;
    let target_mode = if mode == "panel" { "panel" } else { "ball" };

    if target_mode == "panel" {
        // Save ball position before expanding
        if let Ok(pos) = win.outer_position() {
            if let Ok(sz) = win.outer_size() {
                let scale = win.scale_factor().unwrap_or(1.0);
                let lw = sz.width as f64 / scale;
                if lw <= BALL_W + 40.0 {
                    cfg.ball_x = Some(pos.x);
                    cfg.ball_y = Some(pos.y);
                }
            }
        }
        win.set_always_on_top(cfg.always_on_top).ok();
        win.set_resizable(true).ok();
        win.set_size(Size::Logical(LogicalSize::new(PANEL_W, PANEL_H)))
            .map_err(|e| format!("调整面板尺寸失败: {e}"))?;
        clamp_window_to_monitor(&win, PANEL_W, PANEL_H);
        win.show().ok();
        win.set_focus().ok();
    } else {
        win.set_size(Size::Logical(LogicalSize::new(BALL_W, BALL_H)))
            .map_err(|e| format!("收起悬浮球失败: {e}"))?;
        win.set_resizable(false).ok();
        if let (Some(bx), Some(by)) = (cfg.ball_x, cfg.ball_y) {
            win.set_position(Position::Physical(PhysicalPosition::new(bx, by)))
                .ok();
        }
        clamp_window_to_monitor(&win, BALL_W, BALL_H);
        win.set_always_on_top(true).ok();
        win.show().ok();
    }

    let _ = win.eval(format!("document.body.dataset.mode = '{target_mode}'; window.dispatchEvent(new CustomEvent('pifloat-mode', {{ detail: '{target_mode}' }}));"));
    Ok(target_mode.to_string())
}

pub fn toggle_panel(app: &AppHandle, cfg: &mut AppConfig) -> Result<String, String> {
    let win = get_main(app).ok_or_else(|| "主窗口不存在".to_string())?;
    let is_visible = win.is_visible().unwrap_or(true);
    let is_panel = is_currently_panel(&win);
    if !is_visible || !is_panel {
        set_ui_mode(app, "panel", cfg)
    } else {
        set_ui_mode(app, "ball", cfg)
    }
}

pub fn is_currently_panel(win: &WebviewWindow) -> bool {
    if let Ok(sz) = win.outer_size() {
        let scale = win.scale_factor().unwrap_or(1.0);
        (sz.width as f64 / scale) > (BALL_W + 60.0)
    } else {
        false
    }
}

fn clamp_window_to_monitor(win: &WebviewWindow, logical_w: f64, logical_h: f64) {
    let Ok(Some(monitor)) = win.current_monitor() else {
        return;
    };
    let Ok(pos) = win.outer_position() else {
        return;
    };
    let scale = monitor.scale_factor();
    let mpos = monitor.position();
    let msize = monitor.size();

    let win_w = (logical_w * scale).round() as i32;
    let win_h = (logical_h * scale).round() as i32;
    let margin = (12.0 * scale).round() as i32;

    let min_x = mpos.x + margin;
    let min_y = mpos.y + margin;
    let max_x = (mpos.x + msize.width as i32 - win_w - margin).max(min_x);
    let max_y = (mpos.y + msize.height as i32 - win_h - margin).max(min_y);

    let nx = pos.x.clamp(min_x, max_x);
    let ny = pos.y.clamp(min_y, max_y);
    if nx != pos.x || ny != pos.y {
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(nx, ny)));
    }
}

pub fn position_ball_default(app: &AppHandle, cfg: &AppConfig) {
    let Some(win) = get_main(app) else { return };
    if let (Some(bx), Some(by)) = (cfg.ball_x, cfg.ball_y) {
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(bx, by)));
        clamp_window_to_monitor(&win, BALL_W, BALL_H);
        return;
    }
    if let Ok(Some(monitor)) = win.primary_monitor() {
        let scale = monitor.scale_factor();
        let mpos = monitor.position();
        let msize: &PhysicalSize<u32> = monitor.size();
        let x = mpos.x as f64 / scale + msize.width as f64 / scale - BALL_W - 28.0;
        let y = mpos.y as f64 / scale + msize.height as f64 / scale - BALL_H - 96.0;
        let _ = win.set_position(Position::Logical(LogicalPosition::new(x.max(20.0), y.max(20.0))));
    }
}

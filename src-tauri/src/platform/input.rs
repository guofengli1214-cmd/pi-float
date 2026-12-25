use crate::models::{CoordSpace, ScreenActionRequest};
use crate::platform::is_wayland;
use std::io::Write;
use std::process::{Command, Stdio};

pub fn resolve_coordinates(
    x: f64,
    y: f64,
    coord_space: CoordSpace,
    screen_w: u32,
    screen_h: u32,
) -> (i32, i32) {
    let max_x = screen_w.saturating_sub(1) as i32;
    let max_y = screen_h.saturating_sub(1) as i32;
    let (px, py) = match coord_space {
        CoordSpace::Norm1000 => (
            (x / 1000.0 * screen_w as f64).round() as i32,
            (y / 1000.0 * screen_h as f64).round() as i32,
        ),
        CoordSpace::Pixel => (x.round() as i32, y.round() as i32),
    };
    (px.clamp(0, max_x), py.clamp(0, max_y))
}

pub fn probe_screen_size() -> (u32, u32) {
    if which::which("xdotool").is_ok() {
        if let Ok(out) = Command::new("xdotool").arg("getdisplaygeometry").output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                let parts: Vec<&str> = s.split_whitespace().collect();
                if parts.len() == 2 {
                    if let (Ok(w), Ok(h)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                        if w > 0 && h > 0 {
                            return (w, h);
                        }
                    }
                }
            }
        }
    }

    if which::which("xrandr").is_ok() {
        if let Ok(out) = Command::new("xrandr").arg("--current").output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    if let Some(pos) = line.find("current ") {
                        let rest = &line[pos + 8..];
                        let seg: String = rest
                            .chars()
                            .take_while(|c| c.is_ascii_digit() || *c == 'x' || *c == ' ')
                            .collect();
                        let parts: Vec<&str> = seg.split('x').map(|p| p.trim()).collect();
                        if parts.len() == 2 {
                            if let (Ok(w), Ok(h)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                                if w > 0 && h > 0 {
                                    return (w, h);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    if !std::env::var("DISPLAY").unwrap_or_default().is_empty() {
        use x11rb::connection::Connection;
        if let Ok((conn, screen_num)) = x11rb::connect(None) {
            let screen = &conn.setup().roots[screen_num];
            return (screen.width_in_pixels as u32, screen.height_in_pixels as u32);
        }
    }

    (1920, 1080)
}

pub fn detect_input_backend() -> (Option<String>, Option<String>) {
    if is_wayland() {
        let mut found = Vec::new();
        if which::which("ydotool").is_ok() {
            found.push("ydotool");
        }
        if which::which("wtype").is_ok() {
            found.push("wtype");
        }
        if which::which("dotool").is_ok() {
            found.push("dotool");
        }
        if !found.is_empty() {
            return (Some(found.join(" + ")), None);
        }
        if which::which("xdotool").is_ok() && !std::env::var("DISPLAY").unwrap_or_default().is_empty() {
            return (
                Some("xdotool (XWayland only)".to_string()),
                Some("Wayland 原生操作建议安装 ydotool（鼠标/按键）和 wtype（中文输入）".to_string()),
            );
        }
        return (
            None,
            Some("未找到输入模拟工具：Wayland 请安装 ydotool + wtype（或 dotool）".to_string()),
        );
    }

    if which::which("xdotool").is_ok() {
        (Some("xdotool".to_string()), None)
    } else if which::which("dotool").is_ok() {
        (Some("dotool".to_string()), None)
    } else {
        (
            None,
            Some("未找到 X11 输入工具，请安装 xdotool（sudo apt install xdotool）".to_string()),
        )
    }
}

pub fn action_target_pixel(action: &ScreenActionRequest, screen_w: u32, screen_h: u32) -> Option<(i32, i32)> {
    match action {
        ScreenActionRequest::Click { x, y, coord_space, .. }
        | ScreenActionRequest::Move { x, y, coord_space, .. }
        | ScreenActionRequest::Drag { x, y, coord_space, .. } => {
            Some(resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h))
        }
        ScreenActionRequest::Scroll { x: Some(x), y: Some(y), coord_space, .. } => {
            Some(resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h))
        }
        _ => None,
    }
}

pub fn execute_action(action: &ScreenActionRequest, screen_w: u32, screen_h: u32) -> Result<String, String> {
    if is_wayland() {
        execute_wayland(action, screen_w, screen_h)
    } else {
        execute_x11(action, screen_w, screen_h)
    }
}

fn mouse_button_num(button: &str) -> &'static str {
    match button.to_ascii_lowercase().as_str() {
        "right" | "3" => "3",
        "middle" | "2" => "2",
        _ => "1",
    }
}

fn execute_x11(action: &ScreenActionRequest, screen_w: u32, screen_h: u32) -> Result<String, String> {
    if which::which("xdotool").is_err() {
        if which::which("dotool").is_ok() {
            return execute_dotool(action, screen_w, screen_h);
        }
        return Err("未安装 xdotool，请执行 `sudo apt install xdotool`".to_string());
    }

    let run = |args: &[String]| -> Result<(), String> {
        let out = Command::new("xdotool")
            .args(args)
            .output()
            .map_err(|e| format!("调用 xdotool 失败: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("xdotool 执行失败: {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    };

    match action {
        ScreenActionRequest::Click { x, y, button, double, coord_space, .. } => {
            let (px, py) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            let btn = mouse_button_num(button);
            let mut args = vec!["mousemove".into(), px.to_string(), py.to_string(), "click".into()];
            if *double {
                args.push("--repeat".into());
                args.push("2".into());
                args.push("--delay".into());
                args.push("60".into());
            }
            args.push(btn.into());
            run(&args)?;
            Ok(format!("clicked {button} at ({px}, {py}) via xdotool"))
        }
        ScreenActionRequest::Move { x, y, coord_space, .. } => {
            let (px, py) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            run(&["mousemove".into(), px.to_string(), py.to_string()])?;
            Ok(format!("moved to ({px}, {py}) via xdotool"))
        }
        ScreenActionRequest::Drag { x, y, x2, y2, button, coord_space, .. } => {
            let (sx, sy) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            let (ex, ey) = resolve_coordinates(*x2, *y2, *coord_space, screen_w, screen_h);
            let btn = mouse_button_num(button);
            run(&[
                "mousemove".into(), sx.to_string(), sy.to_string(),
                "mousedown".into(), btn.into(),
                "mousemove".into(), ex.to_string(), ey.to_string(),
                "mouseup".into(), btn.into(),
            ])?;
            Ok(format!("dragged ({sx},{sy}) -> ({ex},{ey}) via xdotool"))
        }
        ScreenActionRequest::Scroll { x, y, dx, dy, coord_space, .. } => {
            if let (Some(cx), Some(cy)) = (x, y) {
                let (px, py) = resolve_coordinates(*cx, *cy, *coord_space, screen_w, screen_h);
                run(&["mousemove".into(), px.to_string(), py.to_string()])?;
            }
            if *dy != 0 {
                let btn = if *dy < 0 { "5" } else { "4" };
                let count = dy.unsigned_abs().max(1);
                run(&["click".into(), "--repeat".into(), count.to_string(), btn.into()])?;
            }
            if *dx != 0 {
                let btn = if *dx < 0 { "6" } else { "7" };
                let count = dx.unsigned_abs().max(1);
                run(&["click".into(), "--repeat".into(), count.to_string(), btn.into()])?;
            }
            Ok(format!("scrolled dx={dx} dy={dy} via xdotool"))
        }
        ScreenActionRequest::TypeText { text, .. } => {
            run(&["type".into(), "--delay".into(), "12".into(), "--clearmodifiers".into(), "--".into(), text.clone()])?;
            Ok("typed text via xdotool".to_string())
        }
        ScreenActionRequest::Key { keys, .. } => {
            let normalized = normalize_xdotool_keys(keys);
            run(&["key".into(), "--clearmodifiers".into(), normalized.clone()])?;
            Ok(format!("pressed {normalized} via xdotool"))
        }
    }
}

fn execute_wayland(action: &ScreenActionRequest, screen_w: u32, screen_h: u32) -> Result<String, String> {
    if let ScreenActionRequest::TypeText { text, .. } = action {
        if which::which("wtype").is_ok() {
            let out = Command::new("wtype")
                .arg("--")
                .arg(text)
                .output()
                .map_err(|e| format!("调用 wtype 失败: {e}"))?;
            if out.status.success() {
                return Ok("typed text via wtype".to_string());
            }
        }
    }

    if which::which("dotool").is_ok() {
        return execute_dotool(action, screen_w, screen_h);
    }

    if which::which("ydotool").is_ok() {
        return execute_ydotool(action, screen_w, screen_h);
    }

    if which::which("xdotool").is_ok() && !std::env::var("DISPLAY").unwrap_or_default().is_empty() {
        return execute_x11(action, screen_w, screen_h)
            .map(|msg| format!("{msg} (XWayland fallback)"));
    }

    Err("Wayland 下未找到可用的输入工具。请安装 ydotool + wtype（或 dotool），例如 `sudo apt install ydotool wtype`".to_string())
}

fn execute_dotool(action: &ScreenActionRequest, screen_w: u32, screen_h: u32) -> Result<String, String> {
    let mut script = String::new();
    match action {
        ScreenActionRequest::Click { x, y, button, double, coord_space, .. } => {
            let (px, py) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            let rx = (px as f64 / screen_w.max(1) as f64).clamp(0.0, 1.0);
            let ry = (py as f64 / screen_h.max(1) as f64).clamp(0.0, 1.0);
            script.push_str(&format!("mouseto {rx:.4} {ry:.4}\nclick {button}\n"));
            if *double {
                script.push_str(&format!("click {button}\n"));
            }
        }
        ScreenActionRequest::Move { x, y, coord_space, .. } => {
            let (px, py) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            let rx = (px as f64 / screen_w.max(1) as f64).clamp(0.0, 1.0);
            let ry = (py as f64 / screen_h.max(1) as f64).clamp(0.0, 1.0);
            script.push_str(&format!("mouseto {rx:.4} {ry:.4}\n"));
        }
        ScreenActionRequest::Drag { x, y, x2, y2, button, coord_space, .. } => {
            let (sx, sy) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            let (ex, ey) = resolve_coordinates(*x2, *y2, *coord_space, screen_w, screen_h);
            script.push_str(&format!(
                "mouseto {:.4} {:.4}\nbuttondown {button}\nmouseto {:.4} {:.4}\nbuttonup {button}\n",
                sx as f64 / screen_w.max(1) as f64,
                sy as f64 / screen_h.max(1) as f64,
                ex as f64 / screen_w.max(1) as f64,
                ey as f64 / screen_h.max(1) as f64,
            ));
        }
        ScreenActionRequest::Scroll { dy, dx, .. } => {
            if *dy != 0 {
                script.push_str(&format!("wheel {dy}\n"));
            }
            if *dx != 0 {
                script.push_str(&format!("hwheel {dx}\n"));
            }
        }
        ScreenActionRequest::TypeText { text, .. } => {
            script.push_str(&format!("type {text}\n"));
        }
        ScreenActionRequest::Key { keys, .. } => {
            script.push_str(&format!("key {keys}\n"));
        }
    }

    let mut child = Command::new("dotool")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动 dotool 失败: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(script.as_bytes())
            .map_err(|e| format!("写入 dotool 失败: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("等待 dotool 失败: {e}"))?;
    if out.status.success() {
        Ok("executed via dotool".to_string())
    } else {
        Err(format!("dotool 失败: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn execute_ydotool(action: &ScreenActionRequest, screen_w: u32, screen_h: u32) -> Result<String, String> {
    let run = |args: &[String]| -> Result<(), String> {
        let out = Command::new("ydotool")
            .args(args)
            .output()
            .map_err(|e| format!("调用 ydotool 失败: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("ydotool 失败 (请确认 ydotoold 已运行): {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    };
    match action {
        ScreenActionRequest::Click { x, y, button, double, coord_space, .. } => {
            let (px, py) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            run(&["mousemove".into(), "--absolute".into(), "-x".into(), px.to_string(), "-y".into(), py.to_string()])?;
            let code = match button.to_ascii_lowercase().as_str() {
                "right" | "3" => "0xC1",
                "middle" | "2" => "0xC2",
                _ => "0xC0",
            };
            run(&["click".into(), code.into()])?;
            if *double {
                run(&["click".into(), code.into()])?;
            }
            Ok(format!("clicked at ({px}, {py}) via ydotool"))
        }
        ScreenActionRequest::Move { x, y, coord_space, .. } => {
            let (px, py) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            run(&["mousemove".into(), "--absolute".into(), "-x".into(), px.to_string(), "-y".into(), py.to_string()])?;
            Ok(format!("moved to ({px}, {py}) via ydotool"))
        }
        ScreenActionRequest::Drag { x, y, x2, y2, coord_space, .. } => {
            let (sx, sy) = resolve_coordinates(*x, *y, *coord_space, screen_w, screen_h);
            let (ex, ey) = resolve_coordinates(*x2, *y2, *coord_space, screen_w, screen_h);
            run(&["mousemove".into(), "--absolute".into(), "-x".into(), sx.to_string(), "-y".into(), sy.to_string()])?;
            run(&["click".into(), "0x40".into()])?;
            run(&["mousemove".into(), "--absolute".into(), "-x".into(), ex.to_string(), "-y".into(), ey.to_string()])?;
            run(&["click".into(), "0x80".into()])?;
            Ok(format!("dragged ({sx},{sy}) -> ({ex},{ey}) via ydotool"))
        }
        ScreenActionRequest::Scroll { dy, dx, .. } => {
            run(&["mousemove".into(), "--wheel".into(), "-x".into(), dx.to_string(), "-y".into(), dy.to_string()])?;
            Ok(format!("scrolled dx={dx} dy={dy} via ydotool"))
        }
        ScreenActionRequest::TypeText { text, .. } => {
            run(&["type".into(), "--".into(), text.clone()])?;
            Ok("typed text via ydotool".to_string())
        }
        ScreenActionRequest::Key { keys, .. } => {
            run(&["key".into(), keys.clone()])?;
            Ok(format!("pressed {keys} via ydotool"))
        }
    }
}

fn normalize_xdotool_keys(keys: &str) -> String {
    keys.split('+')
        .map(|part| match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "ctrl".to_string(),
            "alt" => "alt".to_string(),
            "shift" => "shift".to_string(),
            "super" | "meta" | "win" => "super".to_string(),
            "enter" | "return" => "Return".to_string(),
            "esc" | "escape" => "Escape".to_string(),
            "tab" => "Tab".to_string(),
            "space" => "space".to_string(),
            "backspace" => "BackSpace".to_string(),
            "delete" | "del" => "Delete".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            "left" => "Left".to_string(),
            "right" => "Right".to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm1000_maps_and_clamps() {
        assert_eq!(resolve_coordinates(500.0, 250.0, CoordSpace::Norm1000, 1920, 1080), (960, 270));
        assert_eq!(resolve_coordinates(-50.0, 1500.0, CoordSpace::Norm1000, 1920, 1080), (0, 1079));
        assert_eq!(resolve_coordinates(1000.0, 1000.0, CoordSpace::Norm1000, 1920, 1080), (1919, 1079));
    }

    #[test]
    fn pixel_maps_and_clamps() {
        assert_eq!(resolve_coordinates(320.4, 480.6, CoordSpace::Pixel, 1280, 720), (320, 481));
        assert_eq!(resolve_coordinates(2000.0, -10.0, CoordSpace::Pixel, 1280, 720), (1279, 0));
    }

    #[test]
    fn key_normalization_handles_aliases() {
        assert_eq!(normalize_xdotool_keys("Ctrl+Shift+Enter"), "ctrl+shift+Return");
        assert_eq!(normalize_xdotool_keys("meta+space"), "super+space");
    }
}

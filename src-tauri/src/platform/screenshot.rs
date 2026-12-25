use crate::models::ScreenshotResult;
use crate::platform::is_wayland;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use image::{imageops::FilterType, DynamicImage, ImageFormat};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_SEND_WIDTH: u32 = 1600;

pub fn detect_screenshot_backend() -> (Option<String>, Option<String>) {
    if is_wayland() {
        for tool in ["grim", "spectacle", "gnome-screenshot", "flameshot"] {
            if which::which(tool).is_ok() {
                return (Some(tool.to_string()), None);
            }
        }
        if !std::env::var("DISPLAY").unwrap_or_default().is_empty() {
            for tool in ["scrot", "maim", "import", "xfce4-screenshooter"] {
                if which::which(tool).is_ok() {
                    return (
                        Some(format!("{tool} (XWayland)")),
                        Some("Wayland 下建议安装 grim 以获得原生全屏截图能力".to_string()),
                    );
                }
            }
            return (
                Some("x11rb (builtin XWayland fallback)".to_string()),
                Some("Wayland 下建议安装 grim（sudo apt install grim）".to_string()),
            );
        }
        return (
            None,
            Some("未找到截图工具，请安装 grim（Wayland）或 gnome-screenshot".to_string()),
        );
    }

    for tool in ["scrot", "maim", "import", "gnome-screenshot", "xfce4-screenshooter"] {
        if which::which(tool).is_ok() {
            return (Some(tool.to_string()), None);
        }
    }
    if !std::env::var("DISPLAY").unwrap_or_default().is_empty() {
        (Some("x11rb (builtin)".to_string()), None)
    } else {
        (
            None,
            Some("当前处于无图形环境（未检测到 DISPLAY 或 WAYLAND_DISPLAY）".to_string()),
        )
    }
}

pub fn capture_screen(max_width: Option<u32>) -> Result<ScreenshotResult, String> {
    let tmp_dir = std::env::temp_dir().join("pi-float-shots");
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("无法创建截图临时目录: {e}"))?;
    let stamp = uuid::Uuid::new_v4();
    let raw_path = tmp_dir.join(format!("shot-{stamp}.png"));

    let backend = if is_wayland() {
        capture_wayland(&raw_path, &tmp_dir)?
    } else {
        capture_x11(&raw_path)?
    };

    let bytes = fs::read(&raw_path).map_err(|e| format!("读取截图文件失败: {e}"))?;
    let img = image::load_from_memory(&bytes).map_err(|e| format!("解码截图失败: {e}"))?;
    let (original_width, original_height) = (img.width(), img.height());
    let cap_w = max_width.unwrap_or(MAX_SEND_WIDTH);
    let processed = downscale_if_needed(img, cap_w);
    let (width, height) = (processed.width(), processed.height());

    let mut out_buf = Cursor::new(Vec::new());
    processed
        .write_to(&mut out_buf, ImageFormat::Png)
        .map_err(|e| format!("编码 PNG 失败: {e}"))?;
    let encoded = out_buf.into_inner();
    let final_path = if width != original_width {
        let resized_path = tmp_dir.join(format!("shot-{stamp}-scaled.png"));
        let _ = fs::write(&resized_path, &encoded);
        resized_path
    } else {
        raw_path
    };

    // Keep disk usage tidy by cleaning older temp captures (> 12 files)
    prune_old_shots(&tmp_dir, 12);

    Ok(ScreenshotResult {
        path: final_path.to_string_lossy().to_string(),
        base64_png: BASE64.encode(&encoded),
        width,
        height,
        original_width,
        original_height,
        backend,
    })
}

fn downscale_if_needed(img: DynamicImage, max_width: u32) -> DynamicImage {
    if img.width() <= max_width || max_width == 0 {
        img
    } else {
        let ratio = max_width as f64 / img.width() as f64;
        let new_h = (img.height() as f64 * ratio).round().max(1.0) as u32;
        img.resize_exact(max_width, new_h, FilterType::Triangle)
    }
}

fn capture_wayland(out: &Path, tmp_dir: &Path) -> Result<String, String> {
    if run_tool("grim", &[out.to_str().unwrap_or_default()], out) {
        return Ok("grim".to_string());
    }
    if run_tool("spectacle", &["-f", "-b", "-n", "-o", out.to_str().unwrap_or_default()], out) {
        return Ok("spectacle".to_string());
    }
    if run_tool("gnome-screenshot", &["-f", out.to_str().unwrap_or_default()], out) {
        return Ok("gnome-screenshot".to_string());
    }
    if which::which("flameshot").is_ok() {
        let before: Vec<PathBuf> = fs::read_dir(tmp_dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|x| x.path()))
            .collect();
        let status = Command::new("flameshot")
            .args(["full", "-p", tmp_dir.to_str().unwrap_or_default()])
            .status();
        if status.map(|s| s.success()).unwrap_or(false) {
            if let Some(created) = fs::read_dir(tmp_dir)
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok().map(|x| x.path()))
                .find(|p| !before.contains(p) && p.extension().and_then(|s| s.to_str()) == Some("png"))
            {
                let _ = fs::rename(&created, out);
                if out.exists() {
                    return Ok("flameshot".to_string());
                }
            }
        }
    }
    if !std::env::var("DISPLAY").unwrap_or_default().is_empty() {
        return capture_x11(out).map(|b| format!("{b} (XWayland)"));
    }
    Err("Wayland 截图失败：未找到 grim / spectacle / gnome-screenshot / flameshot。建议执行 `sudo apt install grim`".to_string())
}

fn capture_x11(out: &Path) -> Result<String, String> {
    let out_s = out.to_str().unwrap_or_default();
    if run_tool("scrot", &["-o", out_s], out) || run_tool("scrot", &[out_s], out) {
        return Ok("scrot".to_string());
    }
    if run_tool("maim", &[out_s], out) {
        return Ok("maim".to_string());
    }
    if run_tool("import", &["-window", "root", out_s], out) {
        return Ok("import".to_string());
    }
    if run_tool("gnome-screenshot", &["-f", out_s], out) {
        return Ok("gnome-screenshot".to_string());
    }
    if which::which("xfce4-screenshooter").is_ok() {
        let status = Command::new("xfce4-screenshooter")
            .args(["-f", "-s", out_s])
            .status();
        if status.map(|s| s.success()).unwrap_or(false) && non_empty(out) {
            return Ok("xfce4-screenshooter".to_string());
        }
    }
    #[cfg(target_os = "linux")]
    {
        capture_x11rb_builtin(out)?;
        Ok("x11rb (builtin)".to_string())
    }
    #[cfg(not(target_os = "linux"))]
    Err("不支持的非 Linux 平台".to_string())
}

fn run_tool(name: &str, args: &[&str], out: &Path) -> bool {
    if which::which(name).is_err() {
        return false;
    }
    let _ = fs::remove_file(out);
    Command::new(name)
        .args(args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
        && non_empty(out)
}

fn non_empty(path: &Path) -> bool {
    fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn capture_x11rb_builtin(out: &Path) -> Result<(), String> {
    use image::{ImageBuffer, Rgba};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat as XImageFormat};

    let (conn, screen_num) =
        x11rb::connect(None).map_err(|e| format!("无法连接 X11 服务器进行截图: {e}"))?;
    let screen = &conn.setup().roots[screen_num];
    let width = screen.width_in_pixels;
    let height = screen.height_in_pixels;
    let reply = conn
        .get_image(
            XImageFormat::Z_PIXMAP,
            screen.root,
            0,
            0,
            width,
            height,
            !0,
        )
        .map_err(|e| format!("X11 GetImage 请求失败: {e}"))?
        .reply()
        .map_err(|e| format!("X11 GetImage 响应失败: {e}"))?;

    let w = width as usize;
    let h = height as usize;
    let data = &reply.data;
    let bpp = if data.len() >= w * h * 4 {
        4
    } else if data.len() >= w * h * 3 {
        3
    } else {
        return Err(format!(
            "不支持的 X11 像素格式 (depth={}, len={}, {}x{})",
            reply.depth,
            data.len(),
            w,
            h
        ));
    };

    let mut rgba = Vec::with_capacity(w * h * 4);
    for chunk in data.chunks_exact(bpp).take(w * h) {
        // X11 TrueColor ZPixmap on little-endian Linux is BGR(X/A)
        rgba.push(chunk[2]);
        rgba.push(chunk[1]);
        rgba.push(chunk[0]);
        rgba.push(255);
    }

    let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_raw(width as u32, height as u32, rgba)
            .ok_or_else(|| "构造 RGBA 图像缓冲失败".to_string())?;
    img.save(out)
        .map_err(|e| format!("保存内置 X11 截图失败: {e}"))
}

fn prune_old_shots(dir: &Path, keep: usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) != Some("png") {
                return None;
            }
            let modified = e.metadata().ok()?.modified().ok()?;
            Some((modified, p))
        })
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort_by_key(|(t, _)| *t);
    let drop_count = files.len() - keep;
    for (_, path) in files.into_iter().take(drop_count) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn downscale_respects_max_width() {
        let img = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(3200, 1800, Rgba([10, 20, 30, 255])));
        let out = downscale_if_needed(img, 1600);
        assert_eq!(out.width(), 1600);
        assert_eq!(out.height(), 900);
    }

    #[test]
    fn downscale_skips_smaller_image() {
        let img = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(800, 600, Rgba([10, 20, 30, 255])));
        let out = downscale_if_needed(img, 1600);
        assert_eq!(out.width(), 800);
        assert_eq!(out.height(), 600);
    }
}

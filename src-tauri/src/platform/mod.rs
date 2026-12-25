pub mod input;
pub mod screenshot;

pub fn display_server() -> String {
    let wayland = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    let x11 = std::env::var("DISPLAY").unwrap_or_default();
    let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    if !wayland.is_empty() || session_type.eq_ignore_ascii_case("wayland") {
        if !x11.is_empty() {
            "wayland (with XWayland)".to_string()
        } else {
            "wayland".to_string()
        }
    } else if !x11.is_empty() {
        "x11".to_string()
    } else {
        "headless".to_string()
    }
}

pub fn is_wayland() -> bool {
    !std::env::var("WAYLAND_DISPLAY").unwrap_or_default().is_empty()
        || std::env::var("XDG_SESSION_TYPE")
            .unwrap_or_default()
            .eq_ignore_ascii_case("wayland")
}

pub fn desktop_env() -> String {
    std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("DESKTOP_SESSION"))
        .unwrap_or_else(|_| "unknown".to_string())
}

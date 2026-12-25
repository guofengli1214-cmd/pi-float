#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::Write;

fn install_crash_logger() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("[pi-float panic] {info}\n");
        let _ = std::io::stderr().write_all(msg.as_bytes());
        if let Some(dir) = dirs::config_dir() {
            let log_dir = dir.join("pi-float");
            let _ = std::fs::create_dir_all(&log_dir);
            let log_path = log_dir.join("last-crash.log");
            let _ = std::fs::write(&log_path, msg.as_bytes());
        }
        default_hook(info);
    }));
}

fn configure_linux_graphics_env() {
    #[cfg(target_os = "linux")]
    {
        if std::path::Path::new("/dev/nvidia0").exists()
            && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
        {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("ctl") {
        let code = pi_float_lib::ipc::run_ctl_cli(&args[2..]);
        std::process::exit(code);
    }
    install_crash_logger();
    configure_linux_graphics_env();
    pi_float_lib::run()
}

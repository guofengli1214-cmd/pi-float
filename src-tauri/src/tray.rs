use crate::AppState;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

pub fn setup_tray(app: &AppHandle) -> Result<(), String> {
    let toggle = MenuItem::with_id(app, "tray_toggle", "展开 / 收起悬浮窗", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let translate = MenuItem::with_id(app, "tray_translate", "截屏翻译", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let annotate = MenuItem::with_id(app, "tray_annotate", "桌面标注 / 框选截图", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let guide = MenuItem::with_id(app, "tray_guide", "一步步指导当前页面", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let launcher = MenuItem::with_id(app, "tray_launcher", "快捷指令 (Ctrl+K)", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let clear_ann = MenuItem::with_id(app, "tray_clear_ann", "清除桌面标注", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let sep = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let quit = MenuItem::with_id(app, "tray_quit", "退出 Pi Float", true, None::<&str>)
        .map_err(|e| e.to_string())?;

    let menu = Menu::with_items(
        app,
        &[&toggle, &sep, &translate, &annotate, &guide, &launcher, &clear_ann, &sep, &quit],
    )
    .map_err(|e| e.to_string())?;

    let icon_bytes = include_bytes!("../icons/tray.png");
    let icon = Image::from_bytes(icon_bytes).map_err(|e| e.to_string())?;

    TrayIconBuilder::with_id("pi-float-tray")
        .icon(icon)
        .tooltip("Pi Float — 桌面悬浮 AI 助手")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            let app_c = app.clone();
            tauri::async_runtime::spawn(async move {
                handle_tray_action(&app_c, &id).await;
            });
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_c = tray.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    handle_tray_action(&app_c, "tray_toggle").await;
                });
            }
        })
        .build(app)
        .map_err(|e| e.to_string())?;

    Ok(())
}

async fn handle_tray_action(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    match id {
        "tray_toggle" => {
            let mut cfg = state.config.lock().await;
            let _ = crate::window_mgr::toggle_panel(app, &mut cfg);
            let _ = state.store.save_config(&cfg);
        }
        "tray_translate" => {
            let mut cfg = state.config.lock().await;
            let _ = crate::window_mgr::set_ui_mode(app, "panel", &mut cfg);
            let _ = state.store.save_config(&cfg);
            let _ = app.emit("action:trigger", serde_json::json!({ "action": "translate" }));
        }
        "tray_annotate" => {
            let _ = app.emit("action:trigger", serde_json::json!({ "action": "annotate" }));
            let _ = crate::commands::open_snapshot_annotation_internal(app).await;
        }
        "tray_guide" => {
            let mut cfg = state.config.lock().await;
            let _ = crate::window_mgr::set_ui_mode(app, "panel", &mut cfg);
            let _ = state.store.save_config(&cfg);
            let _ = app.emit("action:trigger", serde_json::json!({ "action": "guide" }));
        }
        "tray_launcher" => {
            let mut cfg = state.config.lock().await;
            let _ = crate::window_mgr::set_ui_mode(app, "panel", &mut cfg);
            let _ = state.store.save_config(&cfg);
            let _ = app.emit("action:trigger", serde_json::json!({ "action": "launcher" }));
        }
        "tray_clear_ann" => {
            let _ = state.overlay.close_overlay(app).await;
        }
        "tray_quit" => {
            state.approvals.lock().await.cancel_all();
            state.pi.stop().await;
            app.exit(0);
        }
        _ => {}
    }
}

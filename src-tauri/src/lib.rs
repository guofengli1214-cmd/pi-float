pub mod commands;
pub mod ipc;
pub mod models;
pub mod overlay;
pub mod pi_rpc;
pub mod platform;
pub mod storage;
pub mod tray;
pub mod window_mgr;

use models::{AppConfig, ApprovalHub};
use overlay::OverlayManager;
use pi_rpc::{EventSink, PiManager};
use std::path::PathBuf;
use std::sync::Arc;
use storage::Store;
use tauri::{Emitter, Manager};
use tokio::sync::Mutex;

pub struct AppState {
    pub store: Store,
    pub config: Mutex<AppConfig>,
    pub pi: PiManager,
    pub overlay: Arc<OverlayManager>,
    pub approvals: Mutex<ApprovalHub>,
    pub sock_path: PathBuf,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let store = Store::default_location();
    let _ = store.ensure_system_prompt();
    let initial_cfg = store.load_config();
    let sock_path = ipc::default_socket_path();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let app_c = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app_c.state::<AppState>();
                let mut cfg = state.config.lock().await;
                let _ = window_mgr::set_ui_mode(&app_c, "panel", &mut cfg);
            });
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();
            let sink_handle = handle.clone();
            let event_sink: EventSink = Arc::new(move |event, payload| {
                let _ = sink_handle.emit(event, payload);
            });

            let state = AppState {
                store: store.clone(),
                config: Mutex::new(initial_cfg.clone()),
                pi: PiManager::new(event_sink),
                overlay: Arc::new(OverlayManager::new()),
                approvals: Mutex::new(ApprovalHub::default()),
                sock_path: sock_path.clone(),
            };
            app.manage(state);

            window_mgr::position_ball_default(&handle, &initial_cfg);
            if let Err(e) = tray::setup_tray(&handle) {
                eprintln!("[pi-float] tray init warning: {e}");
            }

            let warnings = commands::apply_global_hotkeys(&handle, &initial_cfg);
            if !warnings.is_empty() {
                eprintln!("[pi-float] global shortcut warnings: {:?}", warnings);
            }

            ipc::spawn_ipc_server(handle.clone(), sock_path.clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::set_ui_mode,
            commands::toggle_panel,
            commands::set_always_on_top,
            commands::pi_status,
            commands::pi_start_or_switch,
            commands::switch_workspace,
            commands::toggle_pin_workspace,
            commands::pi_prompt,
            commands::pi_bash,
            commands::pi_abort,
            commands::pi_new_session,
            commands::pi_compact,
            commands::pi_get_state,
            commands::pi_get_commands,
            commands::pi_get_models,
            commands::pi_set_model,
            commands::pi_set_thinking_level,
            commands::pi_extension_ui_respond,
            commands::capture_screen,
            commands::trigger_translate_screen,
            commands::trigger_step_guide,
            commands::open_interactive_annotation,
            commands::open_snapshot_annotation,
            commands::set_overlay_clickthrough,
            commands::update_overlay_annotations,
            commands::close_overlay,
            commands::get_overlay_state,
            commands::submit_annotated_capture,
            commands::set_safety_mode,
            commands::resolve_approval,
            commands::emergency_stop,
            commands::list_shortcuts,
            commands::save_shortcut,
            commands::delete_shortcut,
            commands::get_diagnostics,
            commands::register_hotkeys,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Pi Float");
}

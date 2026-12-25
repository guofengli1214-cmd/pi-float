use crate::models::{
    AnnotatedSubmitPayload, AnnotationItem, AppConfig, ApprovalDecision, EnvDiagnostics,
    ImageAttachment, OverlayMode, OverlayState, PiStatus, SafetyMode, ScreenshotResult,
    ShortcutItem,
};
use crate::platform::{desktop_env, display_server, input, is_wayland, screenshot};
use crate::storage::expand_tilde;
use crate::AppState;
use serde_json::{json, Value};
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

fn self_binary_path() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "pi-float".to_string())
}

#[tauri::command]
pub async fn get_config(state: tauri::State<'_, AppState>) -> Result<AppConfig, String> {
    Ok(state.config.lock().await.clone())
}

#[tauri::command]
pub async fn save_config(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let mut cfg = config;
    cfg.opacity = cfg.opacity.clamp(0.55, 1.0);
    cfg.current_cwd = expand_tilde(&cfg.current_cwd);
    state
        .store
        .save_config(&cfg)
        .map_err(|e| format!("保存配置失败: {e}"))?;
    *state.config.lock().await = cfg.clone();
    if let Some(win) = crate::window_mgr::get_main(&app) {
        let _ = win.set_always_on_top(cfg.always_on_top);
    }
    let _ = app.emit("config:changed", &cfg);
    Ok(cfg)
}

#[tauri::command]
pub async fn set_ui_mode(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    mode: String,
) -> Result<String, String> {
    let mut cfg = state.config.lock().await;
    let res = crate::window_mgr::set_ui_mode(&app, &mode, &mut cfg)?;
    let _ = state.store.save_config(&cfg);
    Ok(res)
}

#[tauri::command]
pub async fn toggle_panel(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let mut cfg = state.config.lock().await;
    let res = crate::window_mgr::toggle_panel(&app, &mut cfg)?;
    let _ = state.store.save_config(&cfg);
    Ok(res)
}

#[tauri::command]
pub async fn set_always_on_top(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    always_on_top: bool,
) -> Result<(), String> {
    let mut cfg = state.config.lock().await;
    cfg.always_on_top = always_on_top;
    let _ = state.store.save_config(&cfg);
    if let Some(win) = crate::window_mgr::get_main(&app) {
        win.set_always_on_top(always_on_top)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn pi_status(state: tauri::State<'_, AppState>) -> Result<PiStatus, String> {
    let cfg = state.config.lock().await.clone();
    Ok(state.pi.status(cfg.pi_path.as_deref(), &cfg.current_cwd).await)
}

#[tauri::command]
pub async fn pi_start_or_switch(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    cwd: Option<String>,
) -> Result<PiStatus, String> {
    let mut cfg = state.config.lock().await.clone();
    if let Some(dir) = cwd {
        let expanded = expand_tilde(&dir);
        if !Path::new(&expanded).is_dir() {
            return Err(format!("目录不存在: {expanded}"));
        }
        state.store.record_recent_cwd(&mut cfg, &expanded);
        let _ = state.store.save_config(&cfg);
        *state.config.lock().await = cfg.clone();
        let _ = app.emit("config:changed", &cfg);
    }

    let sp = if cfg.inject_system_prompt {
        state.store.ensure_system_prompt().ok()
    } else {
        None
    };

    let sock = state.sock_path.to_string_lossy().to_string();
    let self_bin = self_binary_path();
    state
        .pi
        .start_or_switch(
            cfg.pi_path.as_deref(),
            &cfg.current_cwd,
            sp.as_deref(),
            &sock,
            &self_bin,
        )
        .await
}

#[tauri::command]
pub async fn switch_workspace(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    cwd: String,
) -> Result<(AppConfig, PiStatus), String> {
    let expanded = expand_tilde(&cwd);
    if !Path::new(&expanded).is_dir() {
        return Err(format!("目录不存在: {expanded}"));
    }
    let cfg = {
        let mut guard = state.config.lock().await;
        state.store.record_recent_cwd(&mut guard, &expanded);
        state
            .store
            .save_config(&guard)
            .map_err(|e| format!("保存配置失败: {e}"))?;
        guard.clone()
    };
    let _ = app.emit("config:changed", &cfg);

    let sp = if cfg.inject_system_prompt {
        state.store.ensure_system_prompt().ok()
    } else {
        None
    };
    let sock = state.sock_path.to_string_lossy().to_string();
    let self_bin = self_binary_path();
    let status = state
        .pi
        .start_or_switch(
            cfg.pi_path.as_deref(),
            &cfg.current_cwd,
            sp.as_deref(),
            &sock,
            &self_bin,
        )
        .await
        .unwrap_or(PiStatus {
            running: false,
            found: false,
            binary_path: None,
            version: None,
            cwd: cfg.current_cwd.clone(),
            pid: None,
            last_error: Some("切换目录后未能启动 pi，请检查设置中的 pi 路径".to_string()),
            using_system_prompt: false,
        });
    Ok((cfg, status))
}

#[tauri::command]
pub async fn toggle_pin_workspace(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    cwd: String,
) -> Result<AppConfig, String> {
    let mut cfg = state.config.lock().await;
    state.store.toggle_pinned_cwd(&mut cfg, &cwd);
    state
        .store
        .save_config(&cfg)
        .map_err(|e| format!("保存配置失败: {e}"))?;
    let cloned = cfg.clone();
    let _ = app.emit("config:changed", &cloned);
    Ok(cloned)
}

async fn ensure_pi_running(state: &AppState) -> Result<(), String> {
    if state.pi.is_running().await {
        return Ok(());
    }
    let cfg = state.config.lock().await.clone();
    let sp = if cfg.inject_system_prompt {
        state.store.ensure_system_prompt().ok()
    } else {
        None
    };
    let sock = state.sock_path.to_string_lossy().to_string();
    let self_bin = self_binary_path();
    state
        .pi
        .start_or_switch(
            cfg.pi_path.as_deref(),
            &cfg.current_cwd,
            sp.as_deref(),
            &sock,
            &self_bin,
        )
        .await?;
    Ok(())
}

#[tauri::command]
pub async fn pi_prompt(
    state: tauri::State<'_, AppState>,
    message: String,
    images: Option<Vec<ImageAttachment>>,
    streaming_behavior: Option<String>,
) -> Result<Value, String> {
    ensure_pi_running(&state).await?;
    state
        .pi
        .send_prompt(
            &message,
            images.unwrap_or_default(),
            streaming_behavior.as_deref(),
        )
        .await
}

#[tauri::command]
pub async fn pi_bash(
    state: tauri::State<'_, AppState>,
    command: String,
    exclude_from_context: Option<bool>,
) -> Result<Value, String> {
    ensure_pi_running(&state).await?;
    state
        .pi
        .run_bash(&command, exclude_from_context.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn pi_abort(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    state.approvals.lock().await.cancel_all();
    state.pi.abort_all().await
}

#[tauri::command]
pub async fn pi_new_session(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ensure_pi_running(&state).await?;
    state.pi.new_session().await
}

#[tauri::command]
pub async fn pi_compact(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ensure_pi_running(&state).await?;
    state.pi.compact().await
}

#[tauri::command]
pub async fn pi_get_state(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ensure_pi_running(&state).await?;
    state.pi.get_state().await
}

#[tauri::command]
pub async fn pi_get_commands(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    if !state.pi.is_running().await {
        return Ok(json!({ "success": true, "data": { "commands": [] } }));
    }
    state.pi.get_commands().await
}

#[tauri::command]
pub async fn pi_get_models(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ensure_pi_running(&state).await?;
    state.pi.get_available_models().await
}

#[tauri::command]
pub async fn pi_set_model(
    state: tauri::State<'_, AppState>,
    provider: String,
    model_id: String,
) -> Result<Value, String> {
    ensure_pi_running(&state).await?;
    state.pi.set_model(&provider, &model_id).await
}

#[tauri::command]
pub async fn pi_set_thinking_level(
    state: tauri::State<'_, AppState>,
    level: String,
) -> Result<Value, String> {
    ensure_pi_running(&state).await?;
    state.pi.set_thinking_level(&level).await
}

#[tauri::command]
pub async fn pi_extension_ui_respond(
    state: tauri::State<'_, AppState>,
    id: String,
    payload: Value,
) -> Result<(), String> {
    state.pi.respond_extension_ui(&id, payload).await
}

#[tauri::command]
pub async fn capture_screen(
    app: AppHandle,
    max_width: Option<u32>,
) -> Result<ScreenshotResult, String> {
    // Briefly hide main floating window so it doesn't obscure the capture
    let main_win = crate::window_mgr::get_main(&app);
    let was_visible = main_win.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
    if was_visible {
        if let Some(ref w) = main_win {
            let _ = w.hide();
        }
        tokio::time::sleep(std::time::Duration::from_millis(140)).await;
    }

    let res = tokio::task::spawn_blocking(move || screenshot::capture_screen(max_width)).await;

    if was_visible {
        if let Some(ref w) = main_win {
            let _ = w.show();
        }
    }

    match res {
        Ok(r) => r,
        Err(e) => Err(format!("截图任务异常: {e}")),
    }
}

#[tauri::command]
pub async fn trigger_translate_screen(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<ScreenshotResult, String> {
    let shot = capture_screen(app.clone(), Some(1600)).await?;
    {
        let mut cfg = state.config.lock().await;
        let _ = crate::window_mgr::set_ui_mode(&app, "panel", &mut cfg);
    }
    let _ = app.emit(
        "workflow:screenshot_prompt",
        json!({
            "kind": "translate",
            "screenshot": shot,
        }),
    );
    Ok(shot)
}

#[tauri::command]
pub async fn trigger_step_guide(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<ScreenshotResult, String> {
    let shot = capture_screen(app.clone(), Some(1600)).await?;
    {
        let mut cfg = state.config.lock().await;
        let _ = crate::window_mgr::set_ui_mode(&app, "panel", &mut cfg);
    }
    let _ = app.emit(
        "workflow:screenshot_prompt",
        json!({
            "kind": "guide",
            "screenshot": shot,
        }),
    );
    Ok(shot)
}

#[tauri::command]
pub async fn open_interactive_annotation(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<OverlayState, String> {
    state
        .overlay
        .open_overlay(&app, OverlayMode::InteractiveDesktop, None, None, None)
        .await
}

pub async fn open_snapshot_annotation_internal(app: &AppHandle) -> Result<OverlayState, String> {
    let state = app.state::<AppState>();
    let main_win = crate::window_mgr::get_main(app);
    let was_visible = main_win.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
    if was_visible {
        if let Some(ref w) = main_win {
            let _ = w.hide();
        }
        tokio::time::sleep(std::time::Duration::from_millis(140)).await;
    }

    let shot_res = tokio::task::spawn_blocking(|| screenshot::capture_screen(Some(2560))).await;
    let shot = match shot_res {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            if was_visible {
                if let Some(ref w) = main_win {
                    let _ = w.show();
                }
            }
            return Err(e);
        }
        Err(e) => {
            if was_visible {
                if let Some(ref w) = main_win {
                    let _ = w.show();
                }
            }
            return Err(format!("截图失败: {e}"));
        }
    };

    let data_url = format!("data:image/png;base64,{}", shot.base64_png);
    let overlay_state = state
        .overlay
        .open_overlay(
            app,
            OverlayMode::InteractiveSnapshot,
            Some(data_url),
            Some((shot.width, shot.height)),
            None,
        )
        .await?;

    // Re-show main window silently only when overlay exits or user submits
    Ok(overlay_state)
}

#[tauri::command]
pub async fn open_snapshot_annotation(app: AppHandle) -> Result<OverlayState, String> {
    open_snapshot_annotation_internal(&app).await
}

#[tauri::command]
pub async fn set_overlay_clickthrough(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    clickthrough: bool,
    drawings_json: Option<String>,
) -> Result<OverlayState, String> {
    let st = state
        .overlay
        .set_clickthrough(&app, clickthrough, drawings_json)
        .await?;
    if clickthrough {
        if let Some(w) = crate::window_mgr::get_main(&app) {
            let _ = w.show();
        }
    }
    Ok(st)
}

#[tauri::command]
pub async fn update_overlay_annotations(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    annotations: Vec<AnnotationItem>,
) -> Result<OverlayState, String> {
    state.overlay.set_annotations(&app, annotations).await
}

#[tauri::command]
pub async fn close_overlay(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<OverlayState, String> {
    let st = state.overlay.close_overlay(&app).await?;
    if let Some(w) = crate::window_mgr::get_main(&app) {
        let _ = w.show();
    }
    Ok(st)
}

#[tauri::command]
pub async fn get_overlay_state(state: tauri::State<'_, AppState>) -> Result<OverlayState, String> {
    Ok(state.overlay.get_state().await)
}

#[tauri::command]
pub async fn submit_annotated_capture(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    payload: AnnotatedSubmitPayload,
) -> Result<(), String> {
    let _ = state.overlay.close_overlay(&app).await;
    {
        let mut cfg = state.config.lock().await;
        let _ = crate::window_mgr::set_ui_mode(&app, "panel", &mut cfg);
    }
    let _ = app.emit("overlay:submitted", &payload);
    Ok(())
}

#[tauri::command]
pub async fn set_safety_mode(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    mode: SafetyMode,
) -> Result<AppConfig, String> {
    let mut cfg = state.config.lock().await;
    cfg.safety_mode = mode;
    let _ = state.store.save_config(&cfg);
    let cloned = cfg.clone();
    if mode == SafetyMode::Observe {
        state.approvals.lock().await.cancel_all();
    }
    let _ = app.emit("config:changed", &cloned);
    Ok(cloned)
}

#[tauri::command]
pub async fn resolve_approval(
    state: tauri::State<'_, AppState>,
    id: String,
    decision: ApprovalDecision,
) -> Result<bool, String> {
    Ok(state.approvals.lock().await.resolve(&id, decision))
}

#[tauri::command]
pub async fn emergency_stop(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    state.approvals.lock().await.cancel_all();
    let _ = state.pi.abort_all().await;
    let _ = state.overlay.clear_ripples(&app).await;
    let _ = app.emit("action:trigger", json!({ "action": "stopped" }));
    Ok(())
}

#[tauri::command]
pub async fn list_shortcuts(state: tauri::State<'_, AppState>) -> Result<Vec<ShortcutItem>, String> {
    Ok(state.store.load_shortcuts())
}

#[tauri::command]
pub async fn save_shortcut(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    item: ShortcutItem,
) -> Result<Vec<ShortcutItem>, String> {
    let list = state
        .store
        .upsert_shortcut(item)
        .map_err(|e| format!("保存快捷指令失败: {e}"))?;
    let _ = app.emit("shortcuts:changed", &list);
    Ok(list)
}

#[tauri::command]
pub async fn delete_shortcut(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Vec<ShortcutItem>, String> {
    let list = state
        .store
        .remove_shortcut(&id)
        .map_err(|e| format!("删除快捷指令失败: {e}"))?;
    let _ = app.emit("shortcuts:changed", &list);
    Ok(list)
}

#[tauri::command]
pub async fn get_diagnostics(state: tauri::State<'_, AppState>) -> Result<EnvDiagnostics, String> {
    let cfg = state.config.lock().await.clone();
    let discovered = crate::pi_rpc::discover_pi_binary(cfg.pi_path.as_deref());
    let pi_version = discovered.as_ref().and_then(crate::pi_rpc::probe_pi_version);
    let (shot_backend, shot_hint) = screenshot::detect_screenshot_backend();
    let (input_backend, input_hint) = input::detect_input_backend();
    let (sw, sh) = input::probe_screen_size();
    let wayland_note = if is_wayland() {
        Some("Wayland 桌面可能限制应用直接注册全局快捷键，建议在系统快捷键设置中绑定 `pi-float ctl toggle / translate / annotate-mode / guide / stop`".to_string())
    } else {
        None
    };

    Ok(EnvDiagnostics {
        display_server: display_server(),
        desktop_env: desktop_env(),
        pi_found: discovered.is_some(),
        pi_path: discovered.map(|d| d.path),
        pi_version,
        screenshot_backend: shot_backend,
        screenshot_hint: shot_hint,
        input_backend,
        input_hint,
        wayland_shortcut_note: wayland_note,
        ipc_socket_path: state.sock_path.to_string_lossy().to_string(),
        binary_path: self_binary_path(),
        config_dir: state.store.base_dir().to_string_lossy().to_string(),
        screen_width: sw,
        screen_height: sh,
    })
}

pub fn apply_global_hotkeys(app: &AppHandle, cfg: &AppConfig) -> Vec<String> {
    let mut warnings = Vec::new();
    if std::env::var("DISPLAY").unwrap_or_default().trim().is_empty() {
        warnings.push("未检测到 DISPLAY（纯 Wayland 会话），已跳过 X11 全局快捷键注册；请在系统设置中绑定 `pi-float ctl ...` 命令".to_string());
        return warnings;
    }
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let bindings = [
        ("toggle", cfg.hotkeys.toggle.as_str()),
        ("translate", cfg.hotkeys.translate.as_str()),
        ("annotate", cfg.hotkeys.annotate.as_str()),
        ("guide", cfg.hotkeys.guide.as_str()),
        ("stop", cfg.hotkeys.stop.as_str()),
    ];

    for (action, accel) in bindings {
        let trimmed = accel.trim();
        if trimmed.is_empty() {
            continue;
        }
        let action_name = action.to_string();
        let res = gs.on_shortcut(trimmed, move |app_h, _shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let app_c = app_h.clone();
            let act = action_name.clone();
            tauri::async_runtime::spawn(async move {
                let state = app_c.state::<AppState>();
                match act.as_str() {
                    "toggle" => {
                        let mut cfg = state.config.lock().await;
                        let _ = crate::window_mgr::toggle_panel(&app_c, &mut cfg);
                        let _ = state.store.save_config(&cfg);
                    }
                    "translate" => {
                        let mut cfg = state.config.lock().await;
                        let _ = crate::window_mgr::set_ui_mode(&app_c, "panel", &mut cfg);
                        let _ = app_c.emit("action:trigger", json!({ "action": "translate" }));
                    }
                    "annotate" => {
                        let _ = open_snapshot_annotation_internal(&app_c).await;
                    }
                    "guide" => {
                        let mut cfg = state.config.lock().await;
                        let _ = crate::window_mgr::set_ui_mode(&app_c, "panel", &mut cfg);
                        let _ = app_c.emit("action:trigger", json!({ "action": "guide" }));
                    }
                    "stop" => {
                        state.approvals.lock().await.cancel_all();
                        let _ = state.pi.abort_all().await;
                        let _ = app_c.emit("action:trigger", json!({ "action": "stopped" }));
                    }
                    _ => {}
                }
            });
        });
        if let Err(e) = res {
            warnings.push(format!("{action} ({trimmed}): {e}"));
        }
    }
    warnings
}

#[tauri::command]
pub async fn register_hotkeys(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let cfg = state.config.lock().await.clone();
    Ok(apply_global_hotkeys(&app, &cfg))
}

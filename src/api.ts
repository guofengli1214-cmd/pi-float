import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open } from '@tauri-apps/plugin-dialog';
import type {
  AnnotatedSubmitPayload,
  AnnotationItem,
  AppConfig,
  EnvDiagnostics,
  ImageAttachment,
  OverlayState,
  PiStatus,
  SafetyMode,
  ScreenshotResult,
  ShortcutItem,
} from './types';

export const api = {
  getConfig: () => invoke<AppConfig>('get_config'),
  saveConfig: (config: AppConfig) => invoke<AppConfig>('save_config', { config }),
  setUiMode: (mode: 'ball' | 'panel') => invoke<string>('set_ui_mode', { mode }),
  togglePanel: () => invoke<string>('toggle_panel'),
  setAlwaysOnTop: (alwaysOnTop: boolean) =>
    invoke<void>('set_always_on_top', { alwaysOnTop }),
  startDragging: () => getCurrentWindow().startDragging(),

  pickFolder: async (): Promise<string | null> => {
    const selected = await open({ directory: true, multiple: false, title: '选择工作目录' });
    return typeof selected === 'string' ? selected : null;
  },

  piStatus: () => invoke<PiStatus>('pi_status'),
  piStartOrSwitch: (cwd?: string) => invoke<PiStatus>('pi_start_or_switch', { cwd }),
  switchWorkspace: (cwd: string) => invoke<[AppConfig, PiStatus]>('switch_workspace', { cwd }),
  togglePinWorkspace: (cwd: string) => invoke<AppConfig>('toggle_pin_workspace', { cwd }),

  piPrompt: (
    message: string,
    images?: ImageAttachment[],
    streamingBehavior?: 'steer' | 'followUp'
  ) =>
    invoke<Record<string, unknown>>('pi_prompt', {
      message,
      images: images && images.length > 0 ? images : null,
      streamingBehavior: streamingBehavior ?? null,
    }),
  piBash: (command: string, excludeFromContext = false) =>
    invoke<Record<string, unknown>>('pi_bash', { command, excludeFromContext }),
  piAbort: () => invoke<Record<string, unknown>>('pi_abort'),
  piNewSession: () => invoke<Record<string, unknown>>('pi_new_session'),
  piCompact: () => invoke<Record<string, unknown>>('pi_compact'),
  piGetState: () => invoke<Record<string, unknown>>('pi_get_state'),
  piGetCommands: () => invoke<Record<string, unknown>>('pi_get_commands'),
  piGetModels: () => invoke<Record<string, unknown>>('pi_get_models'),
  piSetModel: (provider: string, modelId: string) =>
    invoke<Record<string, unknown>>('pi_set_model', { provider, modelId }),
  piSetThinkingLevel: (level: string) =>
    invoke<Record<string, unknown>>('pi_set_thinking_level', { level }),
  piExtensionUiRespond: (id: string, payload: Record<string, unknown>) =>
    invoke<void>('pi_extension_ui_respond', { id, payload }),

  captureScreen: (maxWidth?: number) =>
    invoke<ScreenshotResult>('capture_screen', { maxWidth: maxWidth ?? 1600 }),
  triggerTranslateScreen: () => invoke<ScreenshotResult>('trigger_translate_screen'),
  triggerStepGuide: () => invoke<ScreenshotResult>('trigger_step_guide'),

  openInteractiveAnnotation: () => invoke<OverlayState>('open_interactive_annotation'),
  openSnapshotAnnotation: () => invoke<OverlayState>('open_snapshot_annotation'),
  setOverlayClickthrough: (clickthrough: boolean, drawingsJson?: string) =>
    invoke<OverlayState>('set_overlay_clickthrough', {
      clickthrough,
      drawingsJson: drawingsJson ?? null,
    }),
  updateOverlayAnnotations: (annotations: AnnotationItem[]) =>
    invoke<OverlayState>('update_overlay_annotations', { annotations }),
  closeOverlay: () => invoke<OverlayState>('close_overlay'),
  getOverlayState: () => invoke<OverlayState>('get_overlay_state'),
  submitAnnotatedCapture: (payload: AnnotatedSubmitPayload) =>
    invoke<void>('submit_annotated_capture', { payload }),

  setSafetyMode: (mode: SafetyMode) => invoke<AppConfig>('set_safety_mode', { mode }),
  resolveApproval: (id: string, decision: 'allow' | 'deny' | 'allow_auto') =>
    invoke<boolean>('resolve_approval', { id, decision }),
  emergencyStop: () => invoke<void>('emergency_stop'),

  listShortcuts: () => invoke<ShortcutItem[]>('list_shortcuts'),
  saveShortcut: (item: ShortcutItem) => invoke<ShortcutItem[]>('save_shortcut', { item }),
  deleteShortcut: (id: string) => invoke<ShortcutItem[]>('delete_shortcut', { id }),

  getDiagnostics: () => invoke<EnvDiagnostics>('get_diagnostics'),
  registerHotkeys: () => invoke<string[]>('register_hotkeys'),

  on: <T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> =>
    listen<T>(event, (ev) => handler(ev.payload)),
};

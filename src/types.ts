export type SafetyMode = 'observe' | 'confirm' | 'auto';
export type ShortcutKind = 'prompt' | 'shell';
export type CoordSpace = 'norm1000' | 'pixel';
export type OverlayMode =
  | 'hidden'
  | 'click_through'
  | 'interactive_desktop'
  | 'interactive_snapshot';

export interface HotkeyConfig {
  toggle: string;
  translate: string;
  annotate: string;
  guide: string;
  stop: string;
}

export interface AppConfig {
  pi_path: string | null;
  current_cwd: string;
  recent_cwds: string[];
  pinned_cwds: string[];
  safety_mode: SafetyMode;
  theme: 'dark' | 'light' | string;
  opacity: number;
  always_on_top: boolean;
  inject_system_prompt: boolean;
  translate_prompt: string;
  guide_prompt: string;
  hotkeys: HotkeyConfig;
  ball_x: number | null;
  ball_y: number | null;
}

export interface ShortcutItem {
  id: string;
  name: string;
  description: string;
  category: string;
  kind: ShortcutKind;
  content: string;
  auto_screenshot: boolean;
  pinned: boolean;
  created_by: string;
}

export interface PiCommandItem {
  name: string;
  description?: string;
  source?: string;
}

export interface AnnotationItem {
  id: string;
  kind: 'rect' | 'arrow' | 'step' | 'label' | 'highlight' | 'ripple';
  coord_space: CoordSpace;
  x: number;
  y: number;
  x2?: number | null;
  y2?: number | null;
  w?: number | null;
  h?: number | null;
  text?: string | null;
  step_num?: number | null;
  color?: string | null;
  stroke_width?: number | null;
}

export interface OverlayState {
  mode: OverlayMode;
  snapshot_data_url: string | null;
  snapshot_width: number | null;
  snapshot_height: number | null;
  annotations: AnnotationItem[];
  user_drawings_json: string | null;
  screen_width: number;
  screen_height: number;
}

export interface OverlaySummary {
  active: boolean;
  mode: OverlayMode;
  count: number;
  has_drawings: boolean;
}

export interface ImageAttachment {
  type: 'image';
  data: string;
  mimeType: string;
}

export interface ScreenshotResult {
  path: string;
  base64_png: string;
  width: number;
  height: number;
  original_width: number;
  original_height: number;
  backend: string;
}

export interface PiStatus {
  running: boolean;
  found: boolean;
  binary_path: string | null;
  version: string | null;
  cwd: string;
  pid: number | null;
  last_error: string | null;
  using_system_prompt: boolean;
}

export interface PendingApproval {
  id: string;
  summary: string;
  reason: string;
  target_pixel: [number, number] | null;
}

export interface EnvDiagnostics {
  display_server: string;
  desktop_env: string;
  pi_found: boolean;
  pi_path: string | null;
  pi_version: string | null;
  screenshot_backend: string | null;
  screenshot_hint: string | null;
  input_backend: string | null;
  input_hint: string | null;
  wayland_shortcut_note: string | null;
  ipc_socket_path: string;
  binary_path: string;
  config_dir: string;
  screen_width: number;
  screen_height: number;
}

export interface ExtensionUiRequest {
  type: 'extension_ui_request';
  id: string;
  method: 'select' | 'confirm' | 'input' | 'editor' | 'notify' | 'setStatus' | 'setWidget' | 'setTitle' | 'set_editor_text';
  title?: string;
  message?: string;
  options?: string[];
  placeholder?: string;
  prefill?: string;
  notifyType?: 'info' | 'warning' | 'error';
  text?: string;
  timeout?: number;
}

export interface AnnotatedSubmitPayload {
  base64_png: string;
  action: 'attach' | 'translate' | 'guide';
  note?: string | null;
  width: number;
  height: number;
}

export interface ToolCardState {
  id: string;
  name: string;
  args: string;
  output: string;
  isError: boolean;
  done: boolean;
  durationMs?: number;
}

export interface ChatMessage {
  id: string;
  role: 'user' | 'assistant' | 'bash' | 'system';
  text: string;
  thinking?: string;
  images?: ImageAttachment[];
  tools?: ToolCardState[];
  streaming?: boolean;
  isError?: boolean;
  command?: string;
  exitCode?: number | null;
}

export type PiModelInfo = {
  id: string;
  name?: string;
  provider: string;
};

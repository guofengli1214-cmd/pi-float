import { api } from '../api';
import { escapeHtml } from '../markdown';
import type { AppConfig, EnvDiagnostics, SafetyMode } from '../types';

export interface SettingsCallbacks {
  onSave: (cfg: AppConfig) => Promise<void>;
  onRestartPi: () => Promise<void>;
  onClose: () => void;
  onToast: (msg: string) => void;
}

export function renderSettingsDrawer(
  config: AppConfig,
  cb: SettingsCallbacks
): HTMLElement {
  const backdrop = document.createElement('div');
  backdrop.className = 'popover';

  let diag: EnvDiagnostics | null = null;
  let draft: AppConfig = {
    ...config,
    hotkeys: { ...config.hotkeys },
  };

  const render = () => {
    backdrop.innerHTML = `
      <div class="drawer-card">
        <div class="drawer-head">
          <span>设置与环境诊断</span>
          <button class="icon-btn" data-close="1" title="关闭">✕</button>
        </div>
        <div class="drawer-body">
          <div class="field">
            <label>本机 pi 可执行文件路径（留空则自动探测 PATH / nvm / fnm / volta）</label>
            <div class="banner-row" style="flex-wrap:nowrap;">
              <input class="input" id="set-pi-path" value="${escapeHtml(draft.pi_path ?? '')}" placeholder="自动探测" />
              <button class="btn sm" data-restart="1">重连</button>
            </div>
          </div>

          <div class="field">
            <label>屏幕操作安全模式</label>
            <select class="select" id="set-safety">
              <option value="observe" ${draft.safety_mode === 'observe' ? 'selected' : ''}>仅观察（禁用鼠标/键盘操作，仅允许截图和标注）</option>
              <option value="confirm" ${draft.safety_mode === 'confirm' ? 'selected' : ''}>逐次确认（每次点击/输入前弹窗预览并确认）</option>
              <option value="auto" ${draft.safety_mode === 'auto' ? 'selected' : ''}>自动操作（实时执行并高亮闪烁，支持紧急停止）</option>
            </select>
          </div>

          <div class="banner-row" style="justify-content:space-between;">
            <div class="field" style="flex:1;">
              <label>主题</label>
              <select class="select" id="set-theme">
                <option value="dark" ${draft.theme === 'dark' ? 'selected' : ''}>深色（黑曜石）</option>
                <option value="light" ${draft.theme === 'light' ? 'selected' : ''}>浅色（纸张）</option>
              </select>
            </div>
            <div class="field" style="flex:1;">
              <label>面板透明度 (${Math.round(draft.opacity * 100)}%)</label>
              <input type="range" id="set-opacity" min="0.65" max="1" step="0.01" value="${draft.opacity}" />
            </div>
          </div>

          <label class="banner-row" style="font-size:12px; cursor:pointer;">
            <input type="checkbox" id="set-inject-sp" ${draft.inject_system_prompt ? 'checked' : ''} />
            向 Pi 注入桌面能力提示（截图 / 桌面标注 / 操作 / 快捷指令）
          </label>

          <div class="field">
            <label>截屏翻译默认提示词</label>
            <textarea class="textarea" id="set-tr-prompt" rows="2">${escapeHtml(draft.translate_prompt)}</textarea>
          </div>

          <div class="field">
            <label>一步步指导默认提示词</label>
            <textarea class="textarea" id="set-guide-prompt" rows="2">${escapeHtml(draft.guide_prompt)}</textarea>
          </div>

          <div class="field">
            <label>全局快捷键（X11 直接生效；Wayland 请看下方绑定命令）</label>
            <div class="diag-grid">
              <span class="diag-k">唤出/收起</span><input class="input" id="hk-toggle" value="${escapeHtml(draft.hotkeys.toggle)}" />
              <span class="diag-k">截屏翻译</span><input class="input" id="hk-translate" value="${escapeHtml(draft.hotkeys.translate)}" />
              <span class="diag-k">标注/框选</span><input class="input" id="hk-annotate" value="${escapeHtml(draft.hotkeys.annotate)}" />
              <span class="diag-k">一步步指导</span><input class="input" id="hk-guide" value="${escapeHtml(draft.hotkeys.guide)}" />
              <span class="diag-k">紧急停止</span><input class="input" id="hk-stop" value="${escapeHtml(draft.hotkeys.stop)}" />
            </div>
          </div>

          <div class="field">
            <label>Linux 环境诊断</label>
            ${
              diag
                ? `<div class="diag-grid">
                    <span class="diag-k">显示协议</span><span class="diag-v">${escapeHtml(diag.display_server)} (${diag.screen_width}×${diag.screen_height})</span>
                    <span class="diag-k">桌面环境</span><span class="diag-v">${escapeHtml(diag.desktop_env)}</span>
                    <span class="diag-k">本机 Pi</span><span class="diag-v">${diag.pi_found ? escapeHtml(`${diag.pi_version ?? '已找到'} · ${diag.pi_path ?? ''}`) : '未找到'}</span>
                    <span class="diag-k">截图后端</span><span class="diag-v">${escapeHtml(diag.screenshot_backend ?? '不可用')}</span>
                    <span class="diag-k">输入后端</span><span class="diag-v">${escapeHtml(diag.input_backend ?? '不可用')}</span>
                    <span class="diag-k">配置目录</span><span class="diag-v">${escapeHtml(diag.config_dir)}</span>
                  </div>
                  ${diag.screenshot_hint ? `<div class="muted" style="color:var(--accent);">${escapeHtml(diag.screenshot_hint)}</div>` : ''}
                  ${diag.input_hint ? `<div class="muted" style="color:var(--accent);">${escapeHtml(diag.input_hint)}</div>` : ''}
                  ${
                    diag.wayland_shortcut_note
                      ? `<div class="muted" style="margin-top:2px;">${escapeHtml(diag.wayland_shortcut_note)}</div>
                         <button class="btn sm" data-copy-wl="1">复制 Wayland 快捷命令示例</button>`
                      : ''
                  }`
                : '<div class="muted">正在检测本机环境...</div>'
            }
          </div>

          <div class="banner-row" style="justify-content:flex-end; margin-top:4px;">
            <button class="btn" data-close="1">取消</button>
            <button class="btn primary" data-save="1">保存设置</button>
          </div>
        </div>
      </div>
    `;

    backdrop.querySelectorAll('[data-close]').forEach((el) =>
      el.addEventListener('click', cb.onClose)
    );

    backdrop.querySelector('[data-restart]')?.addEventListener('click', async () => {
      draft.pi_path = (backdrop.querySelector('#set-pi-path') as HTMLInputElement).value.trim() || null;
      await cb.onSave(draft);
      await cb.onRestartPi();
      cb.onToast('已重新探测并连接本机 Pi');
      diag = await api.getDiagnostics();
      render();
    });

    backdrop.querySelector('[data-copy-wl]')?.addEventListener('click', async () => {
      const bin = diag?.binary_path || 'pi-float';
      const cmd = [
        `${bin} ctl toggle`,
        `${bin} ctl translate`,
        `${bin} ctl annotate-mode`,
        `${bin} ctl guide`,
        `${bin} ctl stop`,
      ].join('\n');
      await navigator.clipboard.writeText(cmd);
      cb.onToast('已复制 Wayland 绑定命令');
    });

    backdrop.querySelector('[data-save]')?.addEventListener('click', async () => {
      draft.pi_path = (backdrop.querySelector('#set-pi-path') as HTMLInputElement).value.trim() || null;
      draft.safety_mode = (backdrop.querySelector('#set-safety') as HTMLSelectElement).value as SafetyMode;
      draft.theme = (backdrop.querySelector('#set-theme') as HTMLSelectElement).value;
      draft.opacity = Number((backdrop.querySelector('#set-opacity') as HTMLInputElement).value);
      draft.inject_system_prompt = (backdrop.querySelector('#set-inject-sp') as HTMLInputElement).checked;
      draft.translate_prompt = (backdrop.querySelector('#set-tr-prompt') as HTMLTextAreaElement).value.trim();
      draft.guide_prompt = (backdrop.querySelector('#set-guide-prompt') as HTMLTextAreaElement).value.trim();
      draft.hotkeys = {
        toggle: (backdrop.querySelector('#hk-toggle') as HTMLInputElement).value.trim(),
        translate: (backdrop.querySelector('#hk-translate') as HTMLInputElement).value.trim(),
        annotate: (backdrop.querySelector('#hk-annotate') as HTMLInputElement).value.trim(),
        guide: (backdrop.querySelector('#hk-guide') as HTMLInputElement).value.trim(),
        stop: (backdrop.querySelector('#hk-stop') as HTMLInputElement).value.trim(),
      };
      await cb.onSave(draft);
      await api.registerHotkeys();
      cb.onToast('设置已保存');
      cb.onClose();
    });
  };

  backdrop.addEventListener('click', (e) => {
    if (e.target === backdrop) cb.onClose();
  });

  render();
  void api.getDiagnostics().then((d) => {
    diag = d;
    render();
  });
  return backdrop;
}

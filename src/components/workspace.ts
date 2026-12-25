import { api } from '../api';
import { escapeHtml } from '../markdown';
import type { AppConfig } from '../types';

export interface WorkspaceDrawerCallbacks {
  onSelect: (cwd: string) => void;
  onPinToggle: (cwd: string) => void;
  onClose: () => void;
}

export function basename(path: string): string {
  const cleaned = path.replace(/\/+$/, '');
  if (!cleaned) return '/';
  const idx = cleaned.lastIndexOf('/');
  return idx >= 0 ? cleaned.slice(idx + 1) || '/' : cleaned;
}

export function renderWorkspaceDrawer(
  config: AppConfig,
  cb: WorkspaceDrawerCallbacks
): HTMLElement {
  const backdrop = document.createElement('div');
  backdrop.className = 'popover';

  const pinnedSet = new Set(config.pinned_cwds);
  const pinnedList = config.pinned_cwds;
  const recentList = config.recent_cwds.filter((p) => !pinnedSet.has(p));

  const renderItem = (dir: string, pinned: boolean) => `
    <div class="list-item" data-dir="${escapeHtml(dir)}">
      <div class="list-item-main">
        <div class="list-item-title">
          <span>${escapeHtml(basename(dir))}</span>
          ${dir === config.current_cwd ? '<span class="tag ai">当前</span>' : ''}
        </div>
        <div class="list-item-sub">${escapeHtml(dir)}</div>
      </div>
      <button class="icon-btn ${pinned ? 'active' : ''}" data-pin="${escapeHtml(dir)}" title="${pinned ? '取消固定' : '固定常用目录'}">
        ${pinned ? '★' : '☆'}
      </button>
    </div>
  `;

  backdrop.innerHTML = `
    <div class="drawer-card">
      <div class="drawer-head">
        <span>切换工作目录</span>
        <button class="icon-btn" data-close="1" title="关闭">✕</button>
      </div>
      <div class="drawer-body">
        <div class="banner-row">
          <button class="btn primary" data-pick="1">选择文件夹...</button>
          <span class="muted">切换后自动在该目录重启 Pi 会话</span>
        </div>
        <div class="banner-row" style="flex-wrap:nowrap;">
          <input class="input" data-manual="1" placeholder="输入目录路径（支持 ~/...）后回车" value="${escapeHtml(config.current_cwd)}" />
          <button class="btn" data-go="1">切换</button>
        </div>
        ${pinnedList.length ? `<div class="muted" style="margin-top:4px;">已固定</div>${pinnedList.map((d) => renderItem(d, true)).join('')}` : ''}
        <div class="muted" style="margin-top:4px;">最近目录</div>
        ${recentList.length ? recentList.map((d) => renderItem(d, false)).join('') : '<div class="muted">暂无更多最近目录</div>'}
      </div>
    </div>
  `;

  backdrop.addEventListener('click', (e) => {
    if (e.target === backdrop) cb.onClose();
  });
  backdrop.querySelector('[data-close]')?.addEventListener('click', cb.onClose);

  backdrop.querySelector('[data-pick]')?.addEventListener('click', async () => {
    const picked = await api.pickFolder();
    if (picked) {
      cb.onSelect(picked);
      cb.onClose();
    }
  });

  const input = backdrop.querySelector<HTMLInputElement>('[data-manual]')!;
  const submitManual = () => {
    const val = input.value.trim();
    if (val) {
      cb.onSelect(val);
      cb.onClose();
    }
  };
  backdrop.querySelector('[data-go]')?.addEventListener('click', submitManual);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') submitManual();
  });

  backdrop.querySelectorAll<HTMLElement>('[data-pin]').forEach((btn) => {
    btn.addEventListener('click', (e) => {
      e.stopPropagation();
      const dir = btn.dataset.pin;
      if (dir) cb.onPinToggle(dir);
    });
  });

  backdrop.querySelectorAll<HTMLElement>('[data-dir]').forEach((row) => {
    row.addEventListener('click', () => {
      const dir = row.dataset.dir;
      if (dir) {
        cb.onSelect(dir);
        cb.onClose();
      }
    });
  });

  return backdrop;
}

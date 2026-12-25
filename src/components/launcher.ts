import { escapeHtml } from '../markdown';
import type { PiCommandItem, ShortcutItem, ShortcutKind } from '../types';

export interface LauncherCallbacks {
  onRunShortcut: (item: ShortcutItem) => void;
  onRunPiCommand: (cmd: PiCommandItem) => void;
  onSaveShortcut: (item: ShortcutItem) => Promise<void>;
  onDeleteShortcut: (id: string) => Promise<void>;
  onAskPiCreate: () => void;
  onClose: () => void;
}

export function renderLauncherDrawer(
  shortcuts: ShortcutItem[],
  piCommands: PiCommandItem[],
  initialQuery: string,
  cb: LauncherCallbacks
): HTMLElement {
  const backdrop = document.createElement('div');
  backdrop.className = 'popover';

  let editing: ShortcutItem | null = null;
  let query = initialQuery;

  const render = () => {
    if (editing) {
      backdrop.innerHTML = `
        <div class="drawer-card">
          <div class="drawer-head">
            <span>${editing.id ? '编辑快捷指令' : '新建快捷指令 / 脚本'}</span>
            <button class="icon-btn" data-back="1" title="返回">←</button>
          </div>
          <div class="drawer-body">
            <div class="field">
              <label>名称</label>
              <input class="input" id="sc-name" value="${escapeHtml(editing.name)}" placeholder="例如：查看 Docker 日志" />
            </div>
            <div class="field">
              <label>类型</label>
              <select class="select" id="sc-kind">
                <option value="prompt" ${editing.kind === 'prompt' ? 'selected' : ''}>提示词（发给 Pi）</option>
                <option value="shell" ${editing.kind === 'shell' ? 'selected' : ''}>命令行脚本（直接运行 bash）</option>
              </select>
            </div>
            <div class="field">
              <label>分类</label>
              <input class="input" id="sc-cat" value="${escapeHtml(editing.category)}" placeholder="常用 / 运维 / 开发" />
            </div>
            <div class="field">
              <label>说明（可选）</label>
              <input class="input" id="sc-desc" value="${escapeHtml(editing.description)}" placeholder="简短描述用途" />
            </div>
            <div class="field">
              <label>内容</label>
              <textarea class="textarea" id="sc-content" rows="4" placeholder="提示词或 shell 命令">${escapeHtml(editing.content)}</textarea>
            </div>
            <label class="banner-row" style="font-size:12px; cursor:pointer;">
              <input type="checkbox" id="sc-shot" ${editing.auto_screenshot ? 'checked' : ''} />
              执行前自动附带屏幕截图（提示词模式）
            </label>
            <label class="banner-row" style="font-size:12px; cursor:pointer;">
              <input type="checkbox" id="sc-pin" ${editing.pinned ? 'checked' : ''} />
              置顶显示
            </label>
            <div class="banner-row" style="justify-content:flex-end;">
              <button class="btn" data-back="1">取消</button>
              <button class="btn primary" data-save="1">保存</button>
            </div>
          </div>
        </div>
      `;

      backdrop.querySelectorAll('[data-back]').forEach((el) =>
        el.addEventListener('click', () => {
          editing = null;
          render();
        })
      );

      backdrop.querySelector('[data-save]')?.addEventListener('click', async () => {
        const name = (backdrop.querySelector('#sc-name') as HTMLInputElement).value.trim();
        const content = (backdrop.querySelector('#sc-content') as HTMLTextAreaElement).value.trim();
        if (!name || !content) return;
        const item: ShortcutItem = {
          id: editing?.id ?? '',
          name,
          kind: (backdrop.querySelector('#sc-kind') as HTMLSelectElement).value as ShortcutKind,
          category: (backdrop.querySelector('#sc-cat') as HTMLInputElement).value.trim() || '常用',
          description: (backdrop.querySelector('#sc-desc') as HTMLInputElement).value.trim(),
          content,
          auto_screenshot: (backdrop.querySelector('#sc-shot') as HTMLInputElement).checked,
          pinned: (backdrop.querySelector('#sc-pin') as HTMLInputElement).checked,
          created_by: editing?.created_by || 'user',
        };
        await cb.onSaveShortcut(item);
        cb.onClose();
      });
      return;
    }

    const q = query.trim().toLowerCase();
    const filteredSc = shortcuts
      .filter(
        (s) =>
          !q ||
          s.name.toLowerCase().includes(q) ||
          s.description.toLowerCase().includes(q) ||
          s.category.toLowerCase().includes(q) ||
          s.content.toLowerCase().includes(q)
      )
      .sort((a, b) => Number(b.pinned) - Number(a.pinned));

    const filteredPi = piCommands.filter(
      (c) =>
        !q ||
        c.name.toLowerCase().includes(q) ||
        (c.description ?? '').toLowerCase().includes(q)
    );

    backdrop.innerHTML = `
      <div class="drawer-card">
        <div class="drawer-head">
          <span>快捷指令与脚本 (Ctrl+K)</span>
          <div class="banner-row">
            <button class="btn sm" data-ai-new="1">让 Pi 写一个</button>
            <button class="btn sm primary" data-new="1">+ 新建</button>
            <button class="icon-btn" data-close="1" title="关闭">✕</button>
          </div>
        </div>
        <div class="drawer-body">
          <input class="input" id="sc-search" placeholder="搜索快捷提示词、脚本或 Pi /命令..." value="${escapeHtml(query)}" autofocus />
          <div class="muted">本地快捷指令 (${filteredSc.length})</div>
          ${
            filteredSc.length === 0
              ? '<div class="muted">无匹配项</div>'
              : filteredSc
                  .map(
                    (s) => `
                  <div class="list-item" data-run-sc="${escapeHtml(s.id)}">
                    <div class="list-item-main">
                      <div class="list-item-title">
                        ${s.pinned ? '<span style="color:var(--accent);">★</span>' : ''}
                        <span>${escapeHtml(s.name)}</span>
                        <span class="tag ${s.kind === 'shell' ? 'shell' : ''}">${s.kind === 'shell' ? 'SH' : 'AI'}</span>
                        ${s.created_by === 'ai' ? '<span class="tag ai">AI创建</span>' : ''}
                        ${s.auto_screenshot ? '<span class="tag">截图</span>' : ''}
                      </div>
                      <div class="list-item-sub">${escapeHtml(s.description || s.content)}</div>
                    </div>
                    <div class="banner-row" style="flex-wrap:nowrap;">
                      <button class="icon-btn" data-edit-sc="${escapeHtml(s.id)}" title="编辑">✎</button>
                      <button class="icon-btn danger" data-del-sc="${escapeHtml(s.id)}" title="删除">🗑</button>
                    </div>
                  </div>
                `
                  )
                  .join('')
          }
          ${
            filteredPi.length > 0
              ? `<div class="muted" style="margin-top:4px;">Pi 内置扩展 / 技能命令 (${filteredPi.length})</div>` +
                filteredPi
                  .map(
                    (c) => `
                  <div class="list-item" data-run-pi="${escapeHtml(c.name)}">
                    <div class="list-item-main">
                      <div class="list-item-title">
                        <span>/${escapeHtml(c.name)}</span>
                        ${c.source ? `<span class="tag">${escapeHtml(c.source)}</span>` : ''}
                      </div>
                      <div class="list-item-sub">${escapeHtml(c.description || '')}</div>
                    </div>
                  </div>
                `
                  )
                  .join('')
              : ''
          }
        </div>
      </div>
    `;

    const searchInput = backdrop.querySelector<HTMLInputElement>('#sc-search')!;
    searchInput.focus();
    searchInput.setSelectionRange(query.length, query.length);
    searchInput.addEventListener('input', () => {
      query = searchInput.value;
      render();
    });
    searchInput.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') cb.onClose();
      if (e.key === 'Enter' && filteredSc.length > 0) {
        cb.onRunShortcut(filteredSc[0]);
        cb.onClose();
      }
    });

    backdrop.querySelector('[data-close]')?.addEventListener('click', cb.onClose);
    backdrop.querySelector('[data-ai-new]')?.addEventListener('click', () => {
      cb.onAskPiCreate();
      cb.onClose();
    });
    backdrop.querySelector('[data-new]')?.addEventListener('click', () => {
      editing = {
        id: '',
        name: '',
        description: '',
        category: '常用',
        kind: 'prompt',
        content: '',
        auto_screenshot: false,
        pinned: false,
        created_by: 'user',
      };
      render();
    });

    backdrop.querySelectorAll<HTMLElement>('[data-run-sc]').forEach((row) => {
      row.addEventListener('click', () => {
        const sc = shortcuts.find((x) => x.id === row.dataset.runSc);
        if (sc) {
          cb.onRunShortcut(sc);
          cb.onClose();
        }
      });
    });

    backdrop.querySelectorAll<HTMLElement>('[data-edit-sc]').forEach((btn) => {
      btn.addEventListener('click', (e) => {
        e.stopPropagation();
        const sc = shortcuts.find((x) => x.id === btn.dataset.editSc);
        if (sc) {
          editing = { ...sc };
          render();
        }
      });
    });

    backdrop.querySelectorAll<HTMLElement>('[data-del-sc]').forEach((btn) => {
      btn.addEventListener('click', async (e) => {
        e.stopPropagation();
        const id = btn.dataset.delSc;
        if (id) {
          await cb.onDeleteShortcut(id);
          shortcuts = shortcuts.filter((s) => s.id !== id);
          render();
        }
      });
    });

    backdrop.querySelectorAll<HTMLElement>('[data-run-pi]').forEach((row) => {
      row.addEventListener('click', () => {
        const found = piCommands.find((c) => c.name === row.dataset.runPi);
        if (found) {
          cb.onRunPiCommand(found);
          cb.onClose();
        }
      });
    });
  };

  backdrop.addEventListener('click', (e) => {
    if (e.target === backdrop) cb.onClose();
  });

  render();
  return backdrop;
}

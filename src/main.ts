import './styles/main.css';
import { api } from './api';
import { createBallElement, setBallStatus } from './components/ball';
import { renderLauncherDrawer } from './components/launcher';
import { renderSettingsDrawer } from './components/settings';
import { basename, renderWorkspaceDrawer } from './components/workspace';
import { escapeHtml, renderMarkdown } from './markdown';
import type {
  AnnotatedSubmitPayload,
  AppConfig,
  ChatMessage,
  ExtensionUiRequest,
  ImageAttachment,
  OverlaySummary,
  PendingApproval,
  PiCommandItem,
  PiModelInfo,
  PiStatus,
  SafetyMode,
  ScreenshotResult,
  ShortcutItem,
} from './types';

const appRoot = document.getElementById('app')!;

let config: AppConfig;
let piStatus: PiStatus = {
  running: false,
  found: false,
  binary_path: null,
  version: null,
  cwd: '~',
  pid: null,
  last_error: null,
  using_system_prompt: false,
};
let shortcuts: ShortcutItem[] = [];
let piCommands: PiCommandItem[] = [];
let models: PiModelInfo[] = [];
let currentModelLabel = '默认模型';

let messages: ChatMessage[] = [];
let pendingImages: ImageAttachment[] = [];
let isStreaming = false;
let activeAssistantMsg: ChatMessage | null = null;
let activeBashMsg: ChatMessage | null = null;
let activeApproval: PendingApproval | null = null;
let activeExtUi: ExtensionUiRequest | null = null;
let overlaySummary: OverlaySummary = { active: false, mode: 'hidden', count: 0, has_drawings: false };
let guideModeActive = false;
let shellExcludeContext = false;
let toastTimer: number | null = null;
let activeDrawer: HTMLElement | null = null;

// Build static DOM skeleton
const ballEl = createBallElement(() => {
  void expandToPanel();
});

const panelEl = document.createElement('div');
panelEl.className = 'panel';
panelEl.innerHTML = `
  <div class="header" data-drag-bar="1">
    <div class="header-left">
      <div class="brand-mark" title="Pi Float">
        <svg width="15" height="15" viewBox="0 0 32 32" fill="none">
          <path d="M7 11.5H25" stroke="#f5e6cb" stroke-width="3" stroke-linecap="round"/>
          <path d="M12.5 11.5L11 23.5" stroke="#e89b3c" stroke-width="3" stroke-linecap="round"/>
          <path d="M20 11.5V20.5C20 22.8 21.8 23.8 23.8 22.8" stroke="#e89b3c" stroke-width="3" stroke-linecap="round"/>
        </svg>
      </div>
      <button class="cwd-chip" id="btn-cwd" title="点击切换工作目录">
        <span id="cwd-label">~</span>
        <span style="color:var(--text-dim);font-size:10px;">▾</span>
      </button>
    </div>
    <div class="header-actions">
      <button class="icon-btn" id="btn-pin" title="置顶窗口">📌</button>
      <button class="icon-btn" id="btn-new" title="新建会话">＋</button>
      <button class="icon-btn" id="btn-settings" title="设置与环境诊断">⚙</button>
      <button class="icon-btn" id="btn-collapse" title="收起为悬浮球">—</button>
    </div>
  </div>

  <div class="action-strip">
    <button class="pill-btn accent" id="act-translate" title="自动截图并翻译 (Ctrl+Shift+T)">截屏翻译</button>
    <button class="pill-btn" id="act-guide" title="截图分析并一步步标注指导 (Ctrl+Shift+G)">指导</button>
    <button class="pill-btn" id="act-annotate" title="框选截图 / 桌面画板标注 (Ctrl+Shift+A)">标注</button>
    <button class="pill-btn" id="act-launcher" title="快捷指令与脚本 (Ctrl+K)">⚡ 快捷</button>
    <button class="pill-btn safe-confirm" id="act-safety" title="点击切换屏幕操作安全模式">逐次确认</button>
  </div>

  <div id="banners"></div>

  <div class="messages" id="messages"></div>

  <div class="composer">
    <div class="attach-row hidden" id="attach-row"></div>
    <div class="composer-box" id="composer-box">
      <textarea id="prompt-input" rows="2" placeholder="问 Pi、!命令 执行终端、/ 呼出快捷指令、Ctrl+V 贴截图..."></textarea>
      <div class="composer-foot">
        <div class="composer-hint">
          <span class="shell-badge hidden" id="shell-badge">BASH</span>
          <label class="hidden" id="shell-ctx-wrap" style="display:inline-flex;align-items:center;gap:3px;cursor:pointer;">
            <input type="checkbox" id="shell-ctx-chk" checked />加入上下文
          </label>
          <button class="tag" id="btn-model" title="切换模型" style="cursor:pointer;">默认模型</button>
        </div>
        <div class="banner-row">
          <button class="btn sm" id="btn-compact" title="压缩上下文">压缩</button>
          <button class="btn sm danger hidden" id="btn-stop">⏹ 停止</button>
          <button class="btn sm primary" id="btn-send">发送</button>
        </div>
      </div>
    </div>
  </div>
`;

appRoot.appendChild(ballEl);
appRoot.appendChild(panelEl);

const cwdLabel = panelEl.querySelector<HTMLElement>('#cwd-label')!;
const btnPin = panelEl.querySelector<HTMLButtonElement>('#btn-pin')!;
const btnSafety = panelEl.querySelector<HTMLButtonElement>('#act-safety')!;
const bannersEl = panelEl.querySelector<HTMLElement>('#banners')!;
const messagesEl = panelEl.querySelector<HTMLElement>('#messages')!;
const attachRowEl = panelEl.querySelector<HTMLElement>('#attach-row')!;
const composerBox = panelEl.querySelector<HTMLElement>('#composer-box')!;
const promptInput = panelEl.querySelector<HTMLTextAreaElement>('#prompt-input')!;
const shellBadge = panelEl.querySelector<HTMLElement>('#shell-badge')!;
const shellCtxWrap = panelEl.querySelector<HTMLElement>('#shell-ctx-wrap')!;
const shellCtxChk = panelEl.querySelector<HTMLInputElement>('#shell-ctx-chk')!;
const btnModel = panelEl.querySelector<HTMLButtonElement>('#btn-model')!;
const btnStop = panelEl.querySelector<HTMLButtonElement>('#btn-stop')!;
const btnSend = panelEl.querySelector<HTMLButtonElement>('#btn-send')!;

function showToast(msg: string) {
  let el = panelEl.querySelector<HTMLElement>('.toast');
  if (!el) {
    el = document.createElement('div');
    el.className = 'toast';
    panelEl.appendChild(el);
  }
  el.textContent = msg;
  el.classList.remove('hidden');
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => el?.classList.add('hidden'), 2400);
}

function closeDrawer() {
  if (activeDrawer) {
    activeDrawer.remove();
    activeDrawer = null;
  }
}

function openDrawer(el: HTMLElement) {
  closeDrawer();
  activeDrawer = el;
  panelEl.appendChild(el);
}

function applyThemeAndOpacity() {
  document.body.dataset.theme = config.theme === 'light' ? 'light' : 'dark';
  document.documentElement.style.setProperty('--panel-opacity', String(config.opacity ?? 0.96));
  btnPin.classList.toggle('active', config.always_on_top);
  cwdLabel.textContent = basename(config.current_cwd);
  cwdLabel.parentElement?.setAttribute('title', config.current_cwd);

  btnSafety.classList.remove('safe-observe', 'safe-confirm', 'safe-auto');
  if (config.safety_mode === 'observe') {
    btnSafety.textContent = '仅观察';
    btnSafety.classList.add('safe-observe');
  } else if (config.safety_mode === 'auto') {
    btnSafety.textContent = '自动操作';
    btnSafety.classList.add('safe-auto');
  } else {
    btnSafety.textContent = '逐次确认';
    btnSafety.classList.add('safe-confirm');
  }
  updateBallState();
}

function updateBallState() {
  if (activeApproval) {
    setBallStatus(ballEl, 'approval');
  } else if (isStreaming) {
    setBallStatus(ballEl, 'busy');
  } else if (piStatus.running || piStatus.found) {
    setBallStatus(ballEl, 'ready');
  } else {
    setBallStatus(ballEl, 'idle');
  }
  const showStop = isStreaming || config?.safety_mode === 'auto';
  btnStop.classList.toggle('hidden', !showStop);
}

async function expandToPanel() {
  document.body.dataset.mode = 'panel';
  await api.setUiMode('panel');
  promptInput.focus();
}

async function collapseToBall() {
  closeDrawer();
  document.body.dataset.mode = 'ball';
  await api.setUiMode('ball');
}

function renderAttachments() {
  if (pendingImages.length === 0) {
    attachRowEl.classList.add('hidden');
    attachRowEl.innerHTML = '';
    return;
  }
  attachRowEl.classList.remove('hidden');
  attachRowEl.innerHTML = pendingImages
    .map(
      (img, idx) => `
      <div class="attach-chip">
        <img src="data:${escapeHtml(img.mimeType)};base64,${img.data}" alt="attachment" />
        <button data-rm-img="${idx}" title="移除">×</button>
      </div>
    `
    )
    .join('');
  attachRowEl.querySelectorAll<HTMLButtonElement>('[data-rm-img]').forEach((b) => {
    b.addEventListener('click', () => {
      pendingImages.splice(Number(b.dataset.rmImg), 1);
      renderAttachments();
    });
  });
}

function renderBanners() {
  const parts: string[] = [];

  if (!piStatus.found) {
    parts.push(`
      <div class="banner pi-missing">
        <div><strong>未检测到本机 Pi CLI</strong></div>
        <div class="muted">Pi Float 不内置 pi，请先在终端安装 pi 或在设置中指定可执行文件路径。</div>
        <div class="banner-row">
          <button class="btn sm primary" data-open-settings="1">打开设置</button>
          <button class="btn sm" data-retry-pi="1">重新探测</button>
        </div>
      </div>
    `);
  }

  if (activeApproval) {
    parts.push(`
      <div class="banner approval">
        <div><strong>屏幕操作确认</strong> · ${escapeHtml(activeApproval.summary)}</div>
        ${activeApproval.reason ? `<div class="muted">原因：${escapeHtml(activeApproval.reason)}</div>` : ''}
        <div class="banner-row">
          <button class="btn sm ok" data-approve="allow">允许执行</button>
          <button class="btn sm danger" data-approve="deny">拒绝</button>
          <button class="btn sm" data-approve="allow_auto">切换自动模式</button>
        </div>
      </div>
    `);
  }

  if (activeExtUi && ['select', 'confirm', 'input', 'editor'].includes(activeExtUi.method)) {
    const title = escapeHtml(activeExtUi.title || 'Pi 扩展请求交互');
    const msg = escapeHtml(activeExtUi.message || '');
    if (activeExtUi.method === 'confirm') {
      parts.push(`
        <div class="banner approval">
          <div><strong>${title}</strong></div>
          ${msg ? `<div class="muted">${msg}</div>` : ''}
          <div class="banner-row">
            <button class="btn sm ok" data-ext-confirm="true">确认</button>
            <button class="btn sm danger" data-ext-confirm="false">取消</button>
          </div>
        </div>
      `);
    } else if (activeExtUi.method === 'select') {
      const opts = (activeExtUi.options ?? [])
        .map((o) => `<button class="btn sm" data-ext-opt="${escapeHtml(o)}">${escapeHtml(o)}</button>`)
        .join('');
      parts.push(`
        <div class="banner approval">
          <div><strong>${title}</strong></div>
          <div class="banner-row">${opts}<button class="btn sm danger" data-ext-cancel="1">取消</button></div>
        </div>
      `);
    } else {
      const val = escapeHtml(activeExtUi.prefill || '');
      const ph = escapeHtml(activeExtUi.placeholder || '请输入...');
      parts.push(`
        <div class="banner approval">
          <div><strong>${title}</strong></div>
          ${
            activeExtUi.method === 'editor'
              ? `<textarea class="textarea" id="ext-input-val" rows="3" placeholder="${ph}">${val}</textarea>`
              : `<input class="input" id="ext-input-val" value="${val}" placeholder="${ph}" />`
          }
          <div class="banner-row">
            <button class="btn sm primary" data-ext-submit="1">提交</button>
            <button class="btn sm" data-ext-cancel="1">取消</button>
          </div>
        </div>
      `);
    }
  }

  if (overlaySummary.active) {
    parts.push(`
      <div class="banner overlay-bar">
        <span>桌面标注生效中${overlaySummary.count ? ` (${overlaySummary.count})` : ''}</span>
        <div class="banner-row">
          <button class="btn sm" data-ov-edit="1">编辑画板</button>
          <button class="btn sm" data-ov-clear="1">清除</button>
        </div>
      </div>
    `);
  }

  if (guideModeActive) {
    parts.push(`
      <div class="banner guide-bar">
        <span>一步步指导模式</span>
        <div class="banner-row">
          <button class="btn sm primary" data-guide-next="1">已完成此步，截图继续</button>
          <button class="btn sm" data-guide-end="1">结束</button>
        </div>
      </div>
    `);
  }

  bannersEl.innerHTML = parts.join('');

  bannersEl.querySelector('[data-open-settings]')?.addEventListener('click', openSettings);
  bannersEl.querySelector('[data-retry-pi]')?.addEventListener('click', () => void ensurePiConnected());
  bannersEl.querySelectorAll<HTMLButtonElement>('[data-approve]').forEach((b) => {
    b.addEventListener('click', async () => {
      if (!activeApproval) return;
      const decision = b.dataset.approve as 'allow' | 'deny' | 'allow_auto';
      await api.resolveApproval(activeApproval.id, decision);
      activeApproval = null;
      renderBanners();
      updateBallState();
    });
  });

  bannersEl.querySelectorAll<HTMLButtonElement>('[data-ext-confirm]').forEach((b) => {
    b.addEventListener('click', async () => {
      if (!activeExtUi) return;
      await api.piExtensionUiRespond(activeExtUi.id, { confirmed: b.dataset.extConfirm === 'true' });
      activeExtUi = null;
      renderBanners();
    });
  });
  bannersEl.querySelectorAll<HTMLButtonElement>('[data-ext-opt]').forEach((b) => {
    b.addEventListener('click', async () => {
      if (!activeExtUi) return;
      await api.piExtensionUiRespond(activeExtUi.id, { value: b.dataset.extOpt });
      activeExtUi = null;
      renderBanners();
    });
  });
  bannersEl.querySelector('[data-ext-submit]')?.addEventListener('click', async () => {
    if (!activeExtUi) return;
    const val = (bannersEl.querySelector('#ext-input-val') as HTMLInputElement | HTMLTextAreaElement)?.value ?? '';
    await api.piExtensionUiRespond(activeExtUi.id, { value: val });
    activeExtUi = null;
    renderBanners();
  });
  bannersEl.querySelector('[data-ext-cancel]')?.addEventListener('click', async () => {
    if (!activeExtUi) return;
    await api.piExtensionUiRespond(activeExtUi.id, { cancelled: true });
    activeExtUi = null;
    renderBanners();
  });

  bannersEl.querySelector('[data-ov-edit]')?.addEventListener('click', () => {
    void api.setOverlayClickthrough(false);
  });
  bannersEl.querySelector('[data-ov-clear]')?.addEventListener('click', () => {
    void api.closeOverlay();
  });
  bannersEl.querySelector('[data-guide-next]')?.addEventListener('click', () => {
    void runGuideScreenshot('我已完成上一步操作，请查看最新屏幕截图并告诉我下一步（如需高亮请更新桌面 annotate 标注）。');
  });
  bannersEl.querySelector('[data-guide-end]')?.addEventListener('click', () => {
    guideModeActive = false;
    void api.closeOverlay();
    renderBanners();
  });
}

function renderMessages() {
  if (messages.length === 0) {
    messagesEl.innerHTML = `
      <div class="empty-state">
        <div class="brand-mark" style="width:40px;height:40px;border-radius:12px;">
          <svg width="22" height="22" viewBox="0 0 32 32" fill="none">
            <path d="M7 11.5H25" stroke="#f5e6cb" stroke-width="2.8" stroke-linecap="round"/>
            <path d="M12.5 11.5L11 23.5" stroke="#e89b3c" stroke-width="2.8" stroke-linecap="round"/>
            <path d="M20 11.5V20.5C20 22.8 21.8 23.8 23.8 22.8" stroke="#e89b3c" stroke-width="2.8" stroke-linecap="round"/>
          </svg>
        </div>
        <h2>随时待命的桌面 Pi 助手</h2>
        <p>直连你本机安装的 <code>pi</code>，可切换目录、截屏翻译、桌面标注指引、执行命令和保存快捷脚本。</p>
        <div class="starter-grid">
          <button class="starter-card" data-start="translate">
            <strong>截屏翻译</strong>
            <span>识别屏幕外文并逐条翻译</span>
          </button>
          <button class="starter-card" data-start="guide">
            <strong>一步步指导</strong>
            <span>桌面画框箭头带你操作</span>
          </button>
          <button class="starter-card" data-start="annotate">
            <strong>桌面标注画板</strong>
            <span>圈出区域发给 Pi 或钉在桌面</span>
          </button>
          <button class="starter-card" data-start="launcher">
            <strong>快捷指令 / 脚本</strong>
            <span>Ctrl+K 快速调用或让 AI 创建</span>
          </button>
        </div>
      </div>
    `;
    messagesEl.querySelectorAll<HTMLElement>('[data-start]').forEach((card) => {
      card.addEventListener('click', () => {
        const a = card.dataset.start;
        if (a === 'translate') void runTranslateScreenshot();
        if (a === 'guide') void runGuideScreenshot();
        if (a === 'annotate') void api.openSnapshotAnnotation();
        if (a === 'launcher') openLauncher('');
      });
    });
    return;
  }

  messagesEl.innerHTML = messages
    .map((m) => {
      if (m.role === 'system') {
        return `<div class="msg-system ${m.isError ? 'error' : ''}">${escapeHtml(m.text)}</div>`;
      }
      if (m.role === 'user') {
        const imgs = (m.images ?? [])
          .map(
            (img) =>
              `<img class="msg-thumb" data-zoom="data:${escapeHtml(img.mimeType)};base64,${img.data}" src="data:${escapeHtml(img.mimeType)};base64,${img.data}" />`
          )
          .join('');
        return `
          <div class="msg msg-user">
            ${imgs ? `<div class="msg-imgs">${imgs}</div>` : ''}
            <div>${escapeHtml(m.text).replace(/\n/g, '<br>')}</div>
          </div>
        `;
      }
      if (m.role === 'bash') {
        return `
          <div class="msg msg-bash">
            <div class="bash-head">
              <span>$ ${escapeHtml(m.command ?? '')}</span>
              <span>${m.exitCode === undefined || m.exitCode === null ? '运行中...' : `exit ${m.exitCode}`}</span>
            </div>
            <div class="bash-out">${escapeHtml(m.text || '')}</div>
          </div>
        `;
      }
      const thinkHtml = m.thinking
        ? `<details class="fold"><summary><span>思考过程</span></summary><div class="fold-body">${escapeHtml(m.thinking)}</div></details>`
        : '';
      const toolsHtml = (m.tools ?? [])
        .map((t) => {
          const stClass = t.done ? (t.isError ? 'tool-err' : 'tool-ok') : 'tool-run';
          const stText = t.done
            ? `${t.isError ? '失败' : '完成'}${t.durationMs ? ` · ${t.durationMs}ms` : ''}`
            : '执行中...';
          return `
            <details class="fold">
              <summary>
                <span><code>${escapeHtml(t.name)}</code></span>
                <span class="${stClass}">${stText}</span>
              </summary>
              <div class="fold-body">${escapeHtml(t.args ? `args: ${t.args}\n\n` : '')}${escapeHtml(t.output)}</div>
            </details>
          `;
        })
        .join('');
      return `
        <div class="msg msg-assistant">
          ${thinkHtml}
          ${toolsHtml}
          <div class="md">${renderMarkdown(m.text || (m.streaming ? '正在思考...' : ''))}</div>
        </div>
      `;
    })
    .join('');

  messagesEl.scrollTop = messagesEl.scrollHeight;

  // Bind code copy/run & image lightbox
  messagesEl.querySelectorAll<HTMLButtonElement>('[data-copy]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      await navigator.clipboard.writeText(decodeURIComponent(btn.dataset.copy ?? ''));
      showToast('已复制代码');
    });
  });
  messagesEl.querySelectorAll<HTMLButtonElement>('[data-run]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const cmd = decodeURIComponent(btn.dataset.run ?? '').trim();
      if (cmd) void runDirectBash(cmd);
    });
  });
  messagesEl.querySelectorAll<HTMLImageElement>('[data-zoom]').forEach((img) => {
    img.addEventListener('click', () => {
      const box = document.createElement('div');
      box.className = 'img-lightbox';
      box.innerHTML = `<img src="${img.dataset.zoom}" />`;
      box.addEventListener('click', () => box.remove());
      panelEl.appendChild(box);
    });
  });
}

function pushSystem(text: string, isError = false) {
  messages.push({ id: crypto.randomUUID(), role: 'system', text, isError });
  renderMessages();
}

async function ensurePiConnected() {
  try {
    piStatus = await api.piStartOrSwitch(config.current_cwd);
    updateBallState();
    renderBanners();
    await refreshPiMeta();
  } catch (e) {
    piStatus = await api.piStatus();
    renderBanners();
    pushSystem(String(e), true);
  }
}

async function refreshPiMeta() {
  try {
    const cmdRes = await api.piGetCommands();
    const list = (cmdRes?.data as { commands?: PiCommandItem[] } | undefined)?.commands;
    if (Array.isArray(list)) piCommands = list;
  } catch {
    // ignore if pi doesn't support get_commands
  }
  try {
    const stateRes = await api.piGetState();
    const m = (stateRes?.data as { model?: PiModelInfo } | undefined)?.model;
    if (m?.id) {
      currentModelLabel = m.name || m.id;
      btnModel.textContent = currentModelLabel.slice(0, 18);
    }
  } catch {
    // ignore
  }
}

async function sendPrompt(text: string, images?: ImageAttachment[]) {
  const trimmed = text.trim();
  if (!trimmed && (!images || images.length === 0)) return;

  const imgs = images ?? [];
  const wasStreaming = isStreaming;
  messages.push({
    id: crypto.randomUUID(),
    role: 'user',
    text: trimmed,
    images: imgs.length ? imgs : undefined,
  });

  if (wasStreaming) {
    renderMessages();
    try {
      const res = await api.piPrompt(trimmed, imgs, 'steer');
      if (res && res.success === false) {
        pushSystem(`排队失败：${String(res.error ?? '请求被拒绝')}`, true);
      } else {
        showToast('已加入当前对话队列 (steer)');
      }
    } catch (e) {
      pushSystem(`排队失败：${String(e)}`, true);
    }
    return;
  }

  activeAssistantMsg = {
    id: crypto.randomUUID(),
    role: 'assistant',
    text: '',
    thinking: '',
    tools: [],
    streaming: true,
  };
  messages.push(activeAssistantMsg);
  isStreaming = true;
  renderMessages();
  updateBallState();

  try {
    const res = await api.piPrompt(trimmed, imgs);
    if (res && res.success === false) {
      const errMsg = String(res.error ?? '请求被拒绝');
      if (errMsg.toLowerCase().includes('streaming')) {
        const retry = await api.piPrompt(trimmed, imgs, 'steer');
        if (!retry || retry.success !== false) {
          showToast('已加入当前对话队列 (steer)');
          return;
        }
      }
      activeAssistantMsg.streaming = false;
      activeAssistantMsg.text = `错误：${errMsg}`;
      isStreaming = false;
      renderMessages();
      updateBallState();
    } else if ((res?.data as { disposition?: string } | undefined)?.disposition === 'handled') {
      activeAssistantMsg.streaming = false;
      isStreaming = false;
      renderMessages();
      updateBallState();
    }
  } catch (e) {
    const msg = String(e);
    if (msg.toLowerCase().includes('streaming')) {
      try {
        await api.piPrompt(trimmed, imgs, 'steer');
        showToast('已加入当前对话队列 (steer)');
        return;
      } catch {
        // fall through
      }
    }
    if (activeAssistantMsg) {
      activeAssistantMsg.streaming = false;
      activeAssistantMsg.text = `发送失败：${msg}`;
    }
    isStreaming = false;
    renderMessages();
    updateBallState();
  }
}

async function runDirectBash(command: string) {
  const bashMsg: ChatMessage = {
    id: crypto.randomUUID(),
    role: 'bash',
    command,
    text: '',
    exitCode: null,
  };
  activeBashMsg = bashMsg;
  messages.push(bashMsg);
  renderMessages();

  try {
    const res = await api.piBash(command, shellExcludeContext);
    const data = res?.data as { output?: string; exitCode?: number } | undefined;
    if (data) {
      bashMsg.text = data.output ?? bashMsg.text;
      bashMsg.exitCode = data.exitCode ?? 0;
    } else if (res?.success === false) {
      bashMsg.text = String(res.error ?? '执行失败');
      bashMsg.exitCode = 1;
    }
  } catch (e) {
    bashMsg.text = String(e);
    bashMsg.exitCode = 1;
  } finally {
    activeBashMsg = null;
    renderMessages();
  }
}

async function runTranslateScreenshot() {
  try {
    await expandToPanel();
    const shot = await api.captureScreen(1600);
    await sendPrompt(config.translate_prompt, [
      { type: 'image', data: shot.base64_png, mimeType: 'image/png' },
    ]);
  } catch (e) {
    pushSystem(`截屏翻译失败：${String(e)}`, true);
  }
}

async function runGuideScreenshot(customPrompt?: string) {
  try {
    await expandToPanel();
    guideModeActive = true;
    renderBanners();
    const shot = await api.captureScreen(1600);
    await sendPrompt(customPrompt || config.guide_prompt, [
      { type: 'image', data: shot.base64_png, mimeType: 'image/png' },
    ]);
  } catch (e) {
    pushSystem(`指导模式截图失败：${String(e)}`, true);
  }
}

function handlePiEvent(ev: Record<string, unknown>) {
  const type = String(ev.type ?? '');

  if (type === 'process_exited') {
    isStreaming = false;
    piStatus.running = false;
    if (activeAssistantMsg) {
      activeAssistantMsg.streaming = false;
      activeAssistantMsg = null;
    }
    updateBallState();
    renderBanners();
    return;
  }

  if (type === 'extension_ui_request') {
    const req = ev as unknown as ExtensionUiRequest;
    if (req.method === 'notify') {
      showToast(req.message || 'Pi 通知');
    } else if (req.method === 'set_editor_text' && typeof req.text === 'string') {
      promptInput.value = req.text;
    } else if (['select', 'confirm', 'input', 'editor'].includes(req.method)) {
      activeExtUi = req;
      renderBanners();
    }
    return;
  }

  if (type === 'bash_execution_update') {
    const delta = String(ev.delta ?? '');
    if (activeBashMsg && delta) {
      activeBashMsg.text += delta;
      renderMessages();
    }
    return;
  }

  if (type === 'message_start') {
    const role = (ev.message as { role?: string } | undefined)?.role;
    if (role === 'assistant' && !activeAssistantMsg) {
      activeAssistantMsg = {
        id: crypto.randomUUID(),
        role: 'assistant',
        text: '',
        thinking: '',
        tools: [],
        streaming: true,
      };
      messages.push(activeAssistantMsg);
      isStreaming = true;
      updateBallState();
      renderMessages();
    }
    return;
  }

  if (type === 'message_update') {
    if (!activeAssistantMsg) {
      activeAssistantMsg = {
        id: crypto.randomUUID(),
        role: 'assistant',
        text: '',
        thinking: '',
        tools: [],
        streaming: true,
      };
      messages.push(activeAssistantMsg);
    }
    const ame = ev.assistantMessageEvent as { type?: string; delta?: string; content?: string } | undefined;
    if (!ame) return;
    if (ame.type === 'text_delta' && ame.delta) {
      activeAssistantMsg.text += ame.delta;
      renderMessages();
    } else if (ame.type === 'text_end' && typeof ame.content === 'string') {
      activeAssistantMsg.text = ame.content;
      renderMessages();
    } else if (ame.type === 'thinking_delta' && ame.delta) {
      activeAssistantMsg.thinking = (activeAssistantMsg.thinking ?? '') + ame.delta;
      renderMessages();
    } else if (ame.type === 'thinking_end' && typeof ame.content === 'string') {
      activeAssistantMsg.thinking = ame.content;
      renderMessages();
    }
    return;
  }

  if (type === 'tool_execution_start') {
    if (!activeAssistantMsg) return;
    const tools = activeAssistantMsg.tools ?? [];
    const argsStr = ev.args ? JSON.stringify(ev.args) : '';
    tools.push({
      id: String(ev.toolCallId ?? crypto.randomUUID()),
      name: String(ev.toolName ?? 'tool'),
      args: argsStr.slice(0, 500),
      output: '',
      isError: false,
      done: false,
    });
    activeAssistantMsg.tools = tools;
    renderMessages();
    return;
  }

  if (type === 'tool_execution_update') {
    if (!activeAssistantMsg?.tools) return;
    const id = String(ev.toolCallId ?? '');
    const t = activeAssistantMsg.tools.find((x) => x.id === id);
    if (t) {
      t.output = extractContentText(ev.partialResult);
      renderMessages();
    }
    return;
  }

  if (type === 'tool_execution_end') {
    if (!activeAssistantMsg?.tools) return;
    const id = String(ev.toolCallId ?? '');
    const t = activeAssistantMsg.tools.find((x) => x.id === id);
    if (t) {
      t.output = extractContentText(ev.result);
      t.isError = Boolean(ev.isError);
      t.done = true;
      t.durationMs = typeof ev.durationMs === 'number' ? ev.durationMs : undefined;
      renderMessages();
    }
    return;
  }

  if (type === 'message_end') {
    const msg = ev.message as { role?: string; content?: unknown } | undefined;
    if (msg?.role === 'assistant' && activeAssistantMsg) {
      const text = extractContentText(msg);
      if (text) activeAssistantMsg.text = text;
      renderMessages();
    }
    return;
  }

  if (type === 'agent_settled' || (type === 'agent_end' && !ev.willRetry)) {
    isStreaming = false;
    if (activeAssistantMsg) {
      activeAssistantMsg.streaming = false;
      activeAssistantMsg = null;
    }
    updateBallState();
    renderMessages();
  }
}

function extractContentText(obj: unknown): string {
  if (!obj || typeof obj !== 'object') return '';
  const content = (obj as { content?: unknown }).content;
  if (typeof content === 'string') return content;
  if (Array.isArray(content)) {
    return content
      .filter((c) => c && typeof c === 'object' && (c as { type?: string }).type === 'text')
      .map((c) => String((c as { text?: string }).text ?? ''))
      .join('\n');
  }
  return '';
}

function openWorkspaceSwitcher() {
  openDrawer(
    renderWorkspaceDrawer(config, {
      onSelect: async (dir) => {
        const [newCfg, st] = await api.switchWorkspace(dir);
        config = newCfg;
        piStatus = st;
        applyThemeAndOpacity();
        renderBanners();
        pushSystem(`已切换目录至 ${config.current_cwd}`);
        await refreshPiMeta();
      },
      onPinToggle: async (dir) => {
        config = await api.togglePinWorkspace(dir);
        openWorkspaceSwitcher();
      },
      onClose: closeDrawer,
    })
  );
}

function openLauncher(initialQuery: string) {
  openDrawer(
    renderLauncherDrawer(shortcuts, piCommands, initialQuery, {
      onRunShortcut: async (sc) => {
        if (sc.kind === 'shell') {
          await runDirectBash(sc.content);
        } else if (sc.auto_screenshot) {
          const shot = await api.captureScreen(1600);
          await sendPrompt(sc.content, [
            { type: 'image', data: shot.base64_png, mimeType: 'image/png' },
          ]);
        } else {
          await sendPrompt(sc.content);
        }
      },
      onRunPiCommand: async (cmd) => {
        await sendPrompt(`/${cmd.name}`);
      },
      onSaveShortcut: async (item) => {
        shortcuts = await api.saveShortcut(item);
        showToast('已保存快捷指令');
      },
      onDeleteShortcut: async (id) => {
        shortcuts = await api.deleteShortcut(id);
        showToast('已删除快捷指令');
      },
      onAskPiCreate: () => {
        promptInput.value = '请帮我写一个快捷指令或脚本，并用 "$PI_FLOAT_BIN" ctl shortcut-add 注册到快捷面板。需求是：';
        promptInput.focus();
      },
      onClose: closeDrawer,
    })
  );
}

function openSettings() {
  openDrawer(
    renderSettingsDrawer(config, {
      onSave: async (next) => {
        config = await api.saveConfig(next);
        applyThemeAndOpacity();
      },
      onRestartPi: async () => {
        await ensurePiConnected();
      },
      onClose: closeDrawer,
      onToast: showToast,
    })
  );
}

async function openModelPicker() {
  try {
    const res = await api.piGetModels();
    const list = (res?.data as { models?: PiModelInfo[] } | undefined)?.models;
    if (Array.isArray(list)) models = list;
  } catch (e) {
    showToast(`获取模型失败：${String(e)}`);
    return;
  }
  const backdrop = document.createElement('div');
  backdrop.className = 'popover';
  backdrop.innerHTML = `
    <div class="drawer-card">
      <div class="drawer-head">
        <span>切换模型 / 思考等级</span>
        <button class="icon-btn" data-close="1">✕</button>
      </div>
      <div class="drawer-body">
        <div class="banner-row">
          ${['off', 'low', 'medium', 'high']
            .map((lvl) => `<button class="btn sm" data-think="${lvl}">思考: ${lvl}</button>`)
            .join('')}
        </div>
        ${
          models.length === 0
            ? '<div class="muted">未获取到模型列表（请检查本机 Pi 配置）</div>'
            : models
                .map(
                  (m) => `
                <div class="list-item" data-mid="${escapeHtml(m.id)}" data-mprov="${escapeHtml(m.provider)}">
                  <div class="list-item-main">
                    <div class="list-item-title">${escapeHtml(m.name || m.id)}</div>
                    <div class="list-item-sub">${escapeHtml(m.provider)} · ${escapeHtml(m.id)}</div>
                  </div>
                </div>
              `
                )
                .join('')
        }
      </div>
    </div>
  `;
  backdrop.addEventListener('click', (e) => {
    if (e.target === backdrop) closeDrawer();
  });
  backdrop.querySelector('[data-close]')?.addEventListener('click', closeDrawer);
  backdrop.querySelectorAll<HTMLButtonElement>('[data-think]').forEach((b) => {
    b.addEventListener('click', async () => {
      await api.piSetThinkingLevel(b.dataset.think ?? 'medium');
      showToast(`思考等级已切换为 ${b.dataset.think}`);
      closeDrawer();
    });
  });
  backdrop.querySelectorAll<HTMLElement>('[data-mid]').forEach((row) => {
    row.addEventListener('click', async () => {
      const prov = row.dataset.mprov ?? '';
      const mid = row.dataset.mid ?? '';
      await api.piSetModel(prov, mid);
      currentModelLabel = mid;
      btnModel.textContent = mid.slice(0, 18);
      showToast(`已切换模型: ${mid}`);
      closeDrawer();
    });
  });
  openDrawer(backdrop);
}

// Header & Action bar bindings
panelEl.querySelector('[data-drag-bar]')?.addEventListener('mousedown', (e) => {
  const target = e.target as HTMLElement;
  if (target.closest('button')) return;
  void api.startDragging();
});
panelEl.querySelector('#btn-cwd')?.addEventListener('click', openWorkspaceSwitcher);
panelEl.querySelector('#btn-pin')?.addEventListener('click', async () => {
  config.always_on_top = !config.always_on_top;
  await api.setAlwaysOnTop(config.always_on_top);
  applyThemeAndOpacity();
});
panelEl.querySelector('#btn-new')?.addEventListener('click', async () => {
  messages = [];
  renderMessages();
  try {
    await api.piNewSession();
    showToast('已开始新会话');
  } catch {
    // will start on next prompt
  }
});
panelEl.querySelector('#btn-settings')?.addEventListener('click', openSettings);
panelEl.querySelector('#btn-collapse')?.addEventListener('click', () => void collapseToBall());

panelEl.querySelector('#act-translate')?.addEventListener('click', () => void runTranslateScreenshot());
panelEl.querySelector('#act-guide')?.addEventListener('click', () => void runGuideScreenshot());
panelEl.querySelector('#act-annotate')?.addEventListener('click', () => void api.openSnapshotAnnotation());
panelEl.querySelector('#act-launcher')?.addEventListener('click', () => openLauncher(''));
btnSafety.addEventListener('click', async () => {
  const order: SafetyMode[] = ['observe', 'confirm', 'auto'];
  const next = order[(order.indexOf(config.safety_mode) + 1) % order.length];
  config = await api.setSafetyMode(next);
  applyThemeAndOpacity();
  showToast(
    next === 'observe'
      ? '安全模式：仅观察（禁止屏幕操作）'
      : next === 'confirm'
      ? '安全模式：逐次确认'
      : '安全模式：自动操作（随时点停止中断）'
  );
});

panelEl.querySelector('#btn-compact')?.addEventListener('click', async () => {
  try {
    await api.piCompact();
    showToast('已完成上下文压缩');
  } catch (e) {
    showToast(`压缩失败：${String(e)}`);
  }
});
btnModel.addEventListener('click', () => void openModelPicker());
btnStop.addEventListener('click', async () => {
  await api.emergencyStop();
  isStreaming = false;
  updateBallState();
  showToast('已发送紧急停止');
});

const submitComposer = async () => {
  const raw = promptInput.value;
  const trimmed = raw.trim();
  if (!trimmed && pendingImages.length === 0) return;
  promptInput.value = '';
  composerBox.classList.remove('shell-mode');
  shellBadge.classList.add('hidden');
  shellCtxWrap.classList.add('hidden');

  if (trimmed.startsWith('!')) {
    const cmd = trimmed.slice(1).trim();
    if (cmd) await runDirectBash(cmd);
    return;
  }

  const imgs = [...pendingImages];
  pendingImages = [];
  renderAttachments();
  await sendPrompt(trimmed, imgs);
};

btnSend.addEventListener('click', () => void submitComposer());
promptInput.addEventListener('input', () => {
  const val = promptInput.value;
  const isShell = val.startsWith('!');
  composerBox.classList.toggle('shell-mode', isShell);
  shellBadge.classList.toggle('hidden', !isShell);
  shellCtxWrap.classList.toggle('hidden', !isShell);
  if (val === '/') {
    promptInput.value = '';
    openLauncher('');
  }
});
shellCtxChk.addEventListener('change', () => {
  shellExcludeContext = !shellCtxChk.checked;
});
promptInput.addEventListener('keydown', (e) => {
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    void submitComposer();
  }
});

// Paste image support
window.addEventListener('paste', (e) => {
  const items = e.clipboardData?.items;
  if (!items) return;
  for (const item of items) {
    if (item.type.startsWith('image/')) {
      const file = item.getAsFile();
      if (!file) continue;
      const reader = new FileReader();
      reader.onload = () => {
        const res = String(reader.result ?? '');
        const base64 = res.split(',')[1];
        if (base64) {
          pendingImages.push({ type: 'image', data: base64, mimeType: file.type || 'image/png' });
          renderAttachments();
        }
      };
      reader.readAsDataURL(file);
    }
  }
});

window.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    void expandToPanel().then(() => openLauncher(''));
  } else if (e.key === 'Escape') {
    if (activeDrawer) {
      closeDrawer();
    } else if (isStreaming) {
      void api.emergencyStop();
    }
  }
});

window.addEventListener('pifloat-mode', (e) => {
  const mode = (e as CustomEvent<string>).detail;
  document.body.dataset.mode = mode === 'panel' ? 'panel' : 'ball';
});

async function bootstrap() {
  config = await api.getConfig();
  shortcuts = await api.listShortcuts();
  piStatus = await api.piStatus();
  applyThemeAndOpacity();
  renderBanners();
  renderMessages();

  await api.on<Record<string, unknown>>('pi:event', handlePiEvent);
  await api.on<PiStatus>('pi:status', (st) => {
    piStatus = st;
    updateBallState();
    renderBanners();
  });
  await api.on<{ line: string }>('pi:stderr', (p) => {
    if (p.line && !p.line.includes('ExperimentalWarning')) {
      console.warn('[pi]', p.line);
    }
  });
  await api.on<AppConfig>('config:changed', (cfg) => {
    config = cfg;
    applyThemeAndOpacity();
  });
  await api.on<ShortcutItem[]>('shortcuts:changed', (list) => {
    shortcuts = list;
  });
  await api.on<PendingApproval>('approval:request', (req) => {
    activeApproval = req;
    renderBanners();
    updateBallState();
  });
  await api.on<{ id: string }>('approval:resolved', () => {
    activeApproval = null;
    renderBanners();
    updateBallState();
  });
  await api.on<OverlaySummary>('overlay:summary', (sum) => {
    overlaySummary = sum;
    renderBanners();
  });
  await api.on<{ action: string }>('action:trigger', (ev) => {
    if (ev.action === 'translate') void runTranslateScreenshot();
    if (ev.action === 'guide') void runGuideScreenshot();
    if (ev.action === 'launcher') openLauncher('');
    if (ev.action === 'stopped') {
      isStreaming = false;
      activeApproval = null;
      updateBallState();
      renderBanners();
    }
  });
  await api.on<{ kind: string; screenshot: ScreenshotResult }>('workflow:screenshot_prompt', (ev) => {
    const prompt = ev.kind === 'guide' ? config.guide_prompt : config.translate_prompt;
    void sendPrompt(prompt, [
      { type: 'image', data: ev.screenshot.base64_png, mimeType: 'image/png' },
    ]);
  });
  await api.on<AnnotatedSubmitPayload>('overlay:submitted', (payload) => {
    const img: ImageAttachment = {
      type: 'image',
      data: payload.base64_png,
      mimeType: 'image/png',
    };
    if (payload.action === 'translate') {
      void sendPrompt(config.translate_prompt, [img]);
    } else if (payload.action === 'guide') {
      guideModeActive = true;
      renderBanners();
      void sendPrompt(config.guide_prompt, [img]);
    } else {
      pendingImages.push(img);
      renderAttachments();
      promptInput.focus();
      showToast('已附加标注截图');
    }
  });

  if (piStatus.found) {
    void ensurePiConnected();
  }
}

void bootstrap();

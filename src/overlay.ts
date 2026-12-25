import './styles/overlay.css';
import { api } from './api';
import { escapeHtml } from './markdown';
import type { AnnotationItem, OverlayState } from './types';

type Tool = 'crop' | 'pen' | 'rect' | 'arrow' | 'highlighter' | 'step' | 'text';

interface Stroke {
  tool: Exclude<Tool, 'crop'>;
  color: string;
  width: number;
  points?: Array<{ x: number; y: number }>;
  x1?: number;
  y1?: number;
  x2?: number;
  y2?: number;
  text?: string;
  stepNum?: number;
}

const COLORS = ['#e89b3c', '#e5534b', '#2fb380', '#4f9cf9', '#f5f4ef'];
const WIDTHS = [2, 4, 7];

const root = document.getElementById('overlay-root')!;
root.innerHTML = `
  <div class="overlay-stage">
    <img class="overlay-bg" id="bg-img" style="display:none;" alt="" />
    <canvas class="overlay-canvas" id="draw-canvas"></canvas>
    <svg class="overlay-ai-svg" id="ai-svg"></svg>
    <div class="overlay-toolbar hidden" id="toolbar">
      <button class="tb-btn active" data-tool="rect">矩形</button>
      <button class="tb-btn" data-tool="arrow">箭头</button>
      <button class="tb-btn" data-tool="pen">画笔</button>
      <button class="tb-btn" data-tool="highlighter">荧光笔</button>
      <button class="tb-btn" data-tool="step">序号</button>
      <button class="tb-btn" data-tool="text">文字</button>
      <button class="tb-btn" data-tool="crop">框选区域</button>
      <span class="tb-sep"></span>
      ${COLORS.map((c, i) => `<button class="color-dot ${i === 0 ? 'active' : ''}" data-color="${c}" style="background:${c};"></button>`).join('')}
      <span class="tb-sep"></span>
      ${WIDTHS.map((w, i) => `<button class="tb-btn ${i === 1 ? 'active' : ''}" data-width="${w}">${w}px</button>`).join('')}
      <span class="tb-sep"></span>
      <button class="tb-btn" id="btn-undo">撤销</button>
      <button class="tb-btn" id="btn-clear">清空</button>
      <span class="tb-sep"></span>
      <button class="tb-btn ok" id="btn-pin-desktop" title="鼠标穿透，标注保留在桌面上">穿透固定</button>
      <button class="tb-btn primary" id="btn-send-pi">发给 Pi</button>
      <button class="tb-btn" id="btn-translate">翻译</button>
      <button class="tb-btn danger" id="btn-close">退出</button>
    </div>
    <div class="overlay-hint hidden" id="hint">拖拽标注或框选 · Ctrl+Z 撤销 · Esc 退出</div>
  </div>
`;

const bgImg = document.getElementById('bg-img') as HTMLImageElement;
const canvas = document.getElementById('draw-canvas') as HTMLCanvasElement;
const ctx = canvas.getContext('2d')!;
const aiSvg = document.getElementById('ai-svg') as unknown as SVGSVGElement;
const toolbar = document.getElementById('toolbar')!;
const hint = document.getElementById('hint')!;

let state: OverlayState = {
  mode: 'hidden',
  snapshot_data_url: null,
  snapshot_width: null,
  snapshot_height: null,
  annotations: [],
  user_drawings_json: null,
  screen_width: window.innerWidth,
  screen_height: window.innerHeight,
};

let tool: Tool = 'rect';
let color = COLORS[0];
let strokeWidth = WIDTHS[1];
let strokes: Stroke[] = [];
let cropRect: { x: number; y: number; w: number; h: number } | null = null;
let stepCounter = 1;
let isDrawing = false;
let currentStroke: Stroke | null = null;
let cropStart: { x: number; y: number } | null = null;

function resizeCanvas() {
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.round(window.innerWidth * dpr);
  canvas.height = Math.round(window.innerHeight * dpr);
  canvas.style.width = `${window.innerWidth}px`;
  canvas.style.height = `${window.innerHeight}px`;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  redrawCanvas();
  renderAiSvg();
}

function toPx(x: number, y: number, space: 'norm1000' | 'pixel'): [number, number] {
  if (space === 'pixel') {
    return [x, y];
  }
  return [(x / 1000) * window.innerWidth, (y / 1000) * window.innerHeight];
}

function drawStroke(targetCtx: CanvasRenderingContext2D, s: Stroke) {
  targetCtx.save();
  targetCtx.strokeStyle = s.color;
  targetCtx.fillStyle = s.color;
  targetCtx.lineWidth = s.width;
  targetCtx.lineCap = 'round';
  targetCtx.lineJoin = 'round';

  if (s.tool === 'highlighter') {
    targetCtx.globalAlpha = 0.34;
    targetCtx.lineWidth = s.width * 4;
  }

  if ((s.tool === 'pen' || s.tool === 'highlighter') && s.points && s.points.length > 0) {
    targetCtx.beginPath();
    targetCtx.moveTo(s.points[0].x, s.points[0].y);
    for (let i = 1; i < s.points.length; i++) {
      targetCtx.lineTo(s.points[i].x, s.points[i].y);
    }
    targetCtx.stroke();
  } else if (s.tool === 'rect' && s.x1 !== undefined && s.y1 !== undefined && s.x2 !== undefined && s.y2 !== undefined) {
    targetCtx.strokeRect(
      Math.min(s.x1, s.x2),
      Math.min(s.y1, s.y2),
      Math.abs(s.x2 - s.x1),
      Math.abs(s.y2 - s.y1)
    );
  } else if (s.tool === 'arrow' && s.x1 !== undefined && s.y1 !== undefined && s.x2 !== undefined && s.y2 !== undefined) {
    const angle = Math.atan2(s.y2 - s.y1, s.x2 - s.x1);
    const head = Math.max(12, s.width * 3.5);
    targetCtx.beginPath();
    targetCtx.moveTo(s.x1, s.y1);
    targetCtx.lineTo(s.x2, s.y2);
    targetCtx.stroke();
    targetCtx.beginPath();
    targetCtx.moveTo(s.x2, s.y2);
    targetCtx.lineTo(s.x2 - head * Math.cos(angle - Math.PI / 6), s.y2 - head * Math.sin(angle - Math.PI / 6));
    targetCtx.lineTo(s.x2 - head * Math.cos(angle + Math.PI / 6), s.y2 - head * Math.sin(angle + Math.PI / 6));
    targetCtx.closePath();
    targetCtx.fill();
  } else if (s.tool === 'step' && s.x1 !== undefined && s.y1 !== undefined) {
    const r = 14;
    targetCtx.beginPath();
    targetCtx.arc(s.x1, s.y1, r, 0, Math.PI * 2);
    targetCtx.fill();
    targetCtx.fillStyle = '#111216';
    targetCtx.font = 'bold 14px system-ui, sans-serif';
    targetCtx.textAlign = 'center';
    targetCtx.textBaseline = 'middle';
    targetCtx.fillText(String(s.stepNum ?? 1), s.x1, s.y1 + 0.5);
  } else if (s.tool === 'text' && s.x1 !== undefined && s.y1 !== undefined && s.text) {
    targetCtx.font = '600 15px "Noto Sans CJK SC", system-ui, sans-serif';
    const m = targetCtx.measureText(s.text);
    targetCtx.fillStyle = 'rgba(18,19,23,0.82)';
    targetCtx.fillRect(s.x1 - 5, s.y1 - 15, m.width + 10, 22);
    targetCtx.fillStyle = s.color;
    targetCtx.fillText(s.text, s.x1, s.y1 + 1);
  }

  targetCtx.restore();
}

function redrawCanvas() {
  ctx.clearRect(0, 0, window.innerWidth, window.innerHeight);
  for (const s of strokes) drawStroke(ctx, s);
  if (currentStroke) drawStroke(ctx, currentStroke);

  if (cropRect && cropRect.w > 4 && cropRect.h > 4) {
    ctx.save();
    ctx.fillStyle = 'rgba(0, 0, 0, 0.35)';
    ctx.fillRect(0, 0, window.innerWidth, window.innerHeight);
    ctx.clearRect(cropRect.x, cropRect.y, cropRect.w, cropRect.h);
    ctx.strokeStyle = '#e89b3c';
    ctx.lineWidth = 2;
    ctx.setLineDash([6, 4]);
    ctx.strokeRect(cropRect.x, cropRect.y, cropRect.w, cropRect.h);
    ctx.restore();
  }
}

function renderAiSvg() {
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  aiSvg.setAttribute('viewBox', `0 0 ${vw} ${vh}`);
  const items = state.annotations ?? [];

  const defs = `
    <defs>
      <marker id="ai-arrowhead" markerWidth="10" markerHeight="7" refX="8" refY="3.5" orient="auto">
        <polygon points="0 0, 10 3.5, 0 7" fill="#2fb380" />
      </marker>
    </defs>
  `;

  const markup = items
    .map((a: AnnotationItem) => {
      const col = a.color || '#e89b3c';
      const sw = a.stroke_width || 2.5;
      const [x, y] = toPx(a.x, a.y, a.coord_space);
      if (a.kind === 'rect') {
        const [w, h] = toPx(a.w ?? 120, a.h ?? 60, a.coord_space);
        return `
          <rect x="${x}" y="${y}" width="${w}" height="${h}" rx="8"
            fill="${col}22" stroke="${col}" stroke-width="${sw}" />
          ${a.text ? `<g transform="translate(${x}, ${Math.max(24, y - 8)})">
            <rect x="0" y="-18" width="${Math.max(60, a.text.length * 13 + 18)}" height="22" rx="6" fill="rgba(18,19,24,0.9)" stroke="${col}" stroke-width="1"/>
            <text x="9" y="-3" fill="#f3f2ee" font-size="12" font-weight="600">${escapeHtml(a.text)}</text>
          </g>` : ''}
        `;
      }
      if (a.kind === 'highlight') {
        const [w, h] = toPx(a.w ?? 140, a.h ?? 40, a.coord_space);
        return `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="6" fill="${col}44" stroke="none" />`;
      }
      if (a.kind === 'arrow') {
        const [x2, y2] = toPx(a.x2 ?? a.x + 80, a.y2 ?? a.y + 40, a.coord_space);
        return `<line x1="${x}" y1="${y}" x2="${x2}" y2="${y2}" stroke="${col}" stroke-width="${sw}" stroke-linecap="round" marker-end="url(#ai-arrowhead)" />`;
      }
      if (a.kind === 'step') {
        const num = a.step_num ?? 1;
        const txt = a.text ? escapeHtml(a.text) : '';
        return `
          <circle cx="${x}" cy="${y}" r="14" fill="${col}" stroke="#141519" stroke-width="2" />
          <text x="${x}" y="${y + 5}" fill="#141519" font-size="13" font-weight="700" text-anchor="middle">${num}</text>
          ${txt ? `<g transform="translate(${x + 20}, ${y - 11})">
            <rect x="0" y="0" width="${Math.max(60, a.text!.length * 12 + 18)}" height="24" rx="7" fill="rgba(18,19,24,0.92)" stroke="${col}" stroke-width="1.2"/>
            <text x="9" y="16" fill="#f3f2ee" font-size="12" font-weight="500">${txt}</text>
          </g>` : ''}
        `;
      }
      if (a.kind === 'label' && a.text) {
        return `
          <g transform="translate(${x}, ${y})">
            <rect x="0" y="-18" width="${Math.max(54, a.text.length * 12 + 16)}" height="24" rx="6" fill="rgba(18,19,24,0.92)" stroke="${col}" stroke-width="1.2"/>
            <text x="8" y="-2" fill="#f3f2ee" font-size="12">${escapeHtml(a.text)}</text>
          </g>
        `;
      }
      if (a.kind === 'ripple') {
        return `
          <circle cx="${x}" cy="${y}" r="10" fill="${col}55" stroke="${col}" stroke-width="2.5" class="ai-ripple" />
          <circle cx="${x}" cy="${y}" r="5" fill="${col}" />
          ${a.text ? `<g transform="translate(${x + 18}, ${y - 14})">
            <rect x="0" y="0" width="${Math.max(80, a.text.length * 11 + 16)}" height="24" rx="6" fill="rgba(18,19,24,0.92)" stroke="${col}" stroke-width="1"/>
            <text x="8" y="16" fill="#f3f2ee" font-size="11.5">${escapeHtml(a.text)}</text>
          </g>` : ''}
        `;
      }
      return '';
    })
    .join('');

  aiSvg.innerHTML = defs + markup;
}

function applyState(next: OverlayState) {
  state = next;
  const interactive =
    state.mode === 'interactive_desktop' || state.mode === 'interactive_snapshot';
  toolbar.classList.toggle('hidden', !interactive);
  hint.classList.toggle('hidden', !interactive);
  canvas.style.pointerEvents = interactive ? 'auto' : 'none';
  canvas.style.cursor = interactive ? 'crosshair' : 'default';

  if (state.mode === 'interactive_snapshot' && state.snapshot_data_url) {
    bgImg.src = state.snapshot_data_url;
    bgImg.style.display = 'block';
  } else {
    bgImg.style.display = 'none';
    bgImg.removeAttribute('src');
  }

  if (state.user_drawings_json) {
    try {
      const parsed = JSON.parse(state.user_drawings_json) as Stroke[];
      if (Array.isArray(parsed)) strokes = parsed;
    } catch {
      // ignore
    }
  } else if (state.mode === 'hidden') {
    strokes = [];
    cropRect = null;
  }

  resizeCanvas();
}

async function compositeAndSubmit(action: 'attach' | 'translate' | 'guide') {
  const out = document.createElement('canvas');
  const sx = cropRect && cropRect.w > 8 ? cropRect.x : 0;
  const sy = cropRect && cropRect.h > 8 ? cropRect.y : 0;
  const sw = cropRect && cropRect.w > 8 ? cropRect.w : window.innerWidth;
  const sh = cropRect && cropRect.h > 8 ? cropRect.h : window.innerHeight;

  const scale = Math.min(1, 1600 / Math.max(sw, 1));
  out.width = Math.max(1, Math.round(sw * scale));
  out.height = Math.max(1, Math.round(sh * scale));
  const octx = out.getContext('2d')!;
  octx.scale(scale, scale);

  if (state.mode === 'interactive_snapshot' && bgImg.complete && bgImg.naturalWidth > 0) {
    octx.drawImage(bgImg, -sx, -sy, window.innerWidth, window.innerHeight);
  }
  for (const s of strokes) {
    octx.save();
    octx.translate(-sx, -sy);
    drawStroke(octx, s);
    octx.restore();
  }

  const dataUrl = out.toDataURL('image/png');
  const base64 = dataUrl.split(',')[1] ?? '';
  await api.submitAnnotatedCapture({
    base64_png: base64,
    action,
    width: out.width,
    height: out.height,
  });
}

// Canvas pointer events
canvas.addEventListener('pointerdown', (e) => {
  if (state.mode !== 'interactive_desktop' && state.mode !== 'interactive_snapshot') return;
  if (e.button !== 0) return;

  if (tool === 'step') {
    strokes.push({
      tool: 'step',
      color,
      width: strokeWidth,
      x1: e.clientX,
      y1: e.clientY,
      stepNum: stepCounter++,
    });
    redrawCanvas();
    return;
  }

  if (tool === 'text') {
    const inp = document.createElement('input');
    inp.className = 'text-input-float';
    inp.style.left = `${e.clientX}px`;
    inp.style.top = `${e.clientY - 12}px`;
    inp.placeholder = '输入标注文字后回车';
    root.appendChild(inp);
    inp.focus();
    const commit = () => {
      const val = inp.value.trim();
      if (val) {
        strokes.push({ tool: 'text', color, width: strokeWidth, x1: e.clientX, y1: e.clientY, text: val });
        redrawCanvas();
      }
      inp.remove();
    };
    inp.addEventListener('keydown', (ke) => {
      if (ke.key === 'Enter') commit();
      if (ke.key === 'Escape') inp.remove();
    });
    inp.addEventListener('blur', commit);
    return;
  }

  isDrawing = true;
  if (tool === 'crop') {
    cropStart = { x: e.clientX, y: e.clientY };
    cropRect = { x: e.clientX, y: e.clientY, w: 0, h: 0 };
  } else if (tool === 'pen' || tool === 'highlighter') {
    currentStroke = { tool, color, width: strokeWidth, points: [{ x: e.clientX, y: e.clientY }] };
  } else {
    currentStroke = {
      tool,
      color,
      width: strokeWidth,
      x1: e.clientX,
      y1: e.clientY,
      x2: e.clientX,
      y2: e.clientY,
    };
  }
});

canvas.addEventListener('pointermove', (e) => {
  if (!isDrawing) return;
  if (tool === 'crop' && cropStart) {
    cropRect = {
      x: Math.min(cropStart.x, e.clientX),
      y: Math.min(cropStart.y, e.clientY),
      w: Math.abs(e.clientX - cropStart.x),
      h: Math.abs(e.clientY - cropStart.y),
    };
    redrawCanvas();
  } else if (currentStroke) {
    if (currentStroke.points) {
      currentStroke.points.push({ x: e.clientX, y: e.clientY });
    } else {
      currentStroke.x2 = e.clientX;
      currentStroke.y2 = e.clientY;
    }
    redrawCanvas();
  }
});

window.addEventListener('pointerup', () => {
  if (!isDrawing) return;
  isDrawing = false;
  if (currentStroke) {
    strokes.push(currentStroke);
    currentStroke = null;
    redrawCanvas();
  }
  cropStart = null;
});

// Toolbar events
toolbar.querySelectorAll<HTMLButtonElement>('[data-tool]').forEach((btn) => {
  btn.addEventListener('click', () => {
    tool = btn.dataset.tool as Tool;
    toolbar.querySelectorAll('[data-tool]').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
  });
});
toolbar.querySelectorAll<HTMLButtonElement>('[data-color]').forEach((btn) => {
  btn.addEventListener('click', () => {
    color = btn.dataset.color ?? COLORS[0];
    toolbar.querySelectorAll('[data-color]').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
  });
});
toolbar.querySelectorAll<HTMLButtonElement>('[data-width]').forEach((btn) => {
  btn.addEventListener('click', () => {
    strokeWidth = Number(btn.dataset.width ?? 4);
    toolbar.querySelectorAll('[data-width]').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
  });
});

document.getElementById('btn-undo')?.addEventListener('click', () => {
  strokes.pop();
  redrawCanvas();
});
document.getElementById('btn-clear')?.addEventListener('click', () => {
  strokes = [];
  cropRect = null;
  stepCounter = 1;
  redrawCanvas();
});
document.getElementById('btn-pin-desktop')?.addEventListener('click', async () => {
  await api.setOverlayClickthrough(true, JSON.stringify(strokes));
});
document.getElementById('btn-send-pi')?.addEventListener('click', () => void compositeAndSubmit('attach'));
document.getElementById('btn-translate')?.addEventListener('click', () => void compositeAndSubmit('translate'));
document.getElementById('btn-close')?.addEventListener('click', () => void api.closeOverlay());

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    void api.closeOverlay();
  } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
    strokes.pop();
    redrawCanvas();
  }
});

window.addEventListener('resize', resizeCanvas);

async function init() {
  const initial = await api.getOverlayState();
  applyState(initial);
  await api.on<OverlayState>('overlay:state', applyState);
}

void init();

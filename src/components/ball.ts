import { api } from '../api';

export function createBallElement(onExpand: () => void): HTMLElement {
  const wrap = document.createElement('div');
  wrap.className = 'ball-wrap';
  wrap.innerHTML = `
    <div class="ball" data-status="idle" title="Pi Float — 点击展开，拖动移动">
      <svg width="26" height="26" viewBox="0 0 32 32" fill="none" aria-hidden="true">
        <path d="M7 11.5H25" stroke="#f5e6cb" stroke-width="2.7" stroke-linecap="round"/>
        <path d="M6.2 13L7.6 11.5" stroke="#f5e6cb" stroke-width="2.2" stroke-linecap="round"/>
        <path d="M12.5 11.5L11 23.5" stroke="#e89b3c" stroke-width="2.7" stroke-linecap="round"/>
        <path d="M20 11.5V20.5C20 22.8 21.8 23.8 23.8 22.8" stroke="#e89b3c" stroke-width="2.7" stroke-linecap="round" stroke-linejoin="round"/>
      </svg>
      <span class="ball-dot"></span>
    </div>
  `;

  const ball = wrap.querySelector<HTMLElement>('.ball')!;
  let startX = 0;
  let startY = 0;
  let moved = false;
  let down = false;

  ball.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    down = true;
    moved = false;
    startX = e.screenX;
    startY = e.screenY;
  });

  window.addEventListener('pointermove', (e) => {
    if (!down || moved) return;
    if (Math.hypot(e.screenX - startX, e.screenY - startY) > 4) {
      moved = true;
      void api.startDragging();
    }
  });

  window.addEventListener('pointerup', () => {
    if (down && !moved) {
      onExpand();
    }
    down = false;
    moved = false;
  });

  ball.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    onExpand();
  });

  return wrap;
}

export function setBallStatus(root: HTMLElement, status: 'idle' | 'ready' | 'busy' | 'approval'): void {
  const ball = root.querySelector<HTMLElement>('.ball');
  if (ball) ball.dataset.status = status;
}

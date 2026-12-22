// 工作台镜头特效：视图切换扫描线、跨视图跳转的视线激光、状态栏脉冲。
// 与原型的 Camera Sweep / Sightline Laser 对齐；元素由 App 外壳常驻挂载。

const WORKSTATION = 'workstation';

function workstationPoint(el: Element): { x: number; y: number } | null {
  const ws = document.getElementById(WORKSTATION);
  if (!ws) return null;
  const r = el.getBoundingClientRect();
  const w = ws.getBoundingClientRect();
  return { x: r.left + r.width / 2 - w.left, y: r.top + r.height / 2 - w.top };
}

export type Anchor = { x: number; y: number };

/** 记录源元素在工作台内的锚点（须在视图切换导致其卸载之前调用）。 */
export function anchorOf(el: Element | null): Anchor | null {
  return el ? workstationPoint(el) : null;
}

/** 视图切换时的一道镜头扫描线。 */
export function triggerCameraSweep() {
  const line = document.getElementById('camera-scanline');
  if (!line) return;
  line.classList.remove('sweep');
  void line.offsetWidth;
  line.classList.add('sweep');
}

/** 从锚点射向目标元素的视线激光（贝塞尔弧线，0.8s 后消失）。 */
export function shootSightline(from: Anchor | null, toEl: Element | null) {
  const svg = document.getElementById('sightline-svg');
  const to = toEl ? workstationPoint(toEl) : null;
  if (!svg || !from || !to) return;
  const cx = (from.x + to.x) / 2;
  const cy = Math.min(from.y, to.y) - 55;
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', `M ${from.x} ${from.y} Q ${cx} ${cy} ${to.x} ${to.y}`);
  path.setAttribute('class', 'sightline-path');
  svg.appendChild(path);
  setTimeout(() => path.remove(), 800);
}

/** 状态栏脉冲；传入 text 时同时更新左侧状态文案。 */
export function pulseStatusBar() {
  const bar = document.getElementById('status-bar');
  if (!bar) return;
  bar.classList.remove('pulse-wave');
  void bar.offsetWidth;
  bar.classList.add('pulse-wave');
}

/** 重放元素上的一次性动画类（如 page-flip / eink-flash / slam）。 */
export function replayClass(el: Element | null, cls: string) {
  if (!el) return;
  el.classList.remove(cls);
  void (el as HTMLElement).offsetWidth;
  el.classList.add(cls);
}

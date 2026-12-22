// 镜头导览：按剧本自动切换视图（与原型 Cinema Director Tour 对齐）。
import type { ViewName } from '../state/store';
import type { I18nKey } from '../i18n';

type Translate = (key: I18nKey) => string;

interface Scene {
  delay: number;
  cap: I18nKey;
  step: string;
  fn: () => void;
}

let timers: ReturnType<typeof setTimeout>[] = [];
let active = false;

export function isTourActive(): boolean {
  return active;
}

export function stopCinemaTour() {
  active = false;
  timers.forEach(clearTimeout);
  timers = [];
  document.getElementById('director-hud')?.classList.remove('visible');
}

export function startCinemaTour(
  setView: (v: ViewName) => void,
  toast: (msg: string, accent?: string) => void,
  t: Translate,
) {
  stopCinemaTour();
  active = true;
  document.getElementById('director-hud')?.classList.add('visible');

  const script: Scene[] = [
    { delay: 0, cap: 'tour_1', step: '1 / 6', fn: () => setView('overview') },
    {
      delay: 2600, cap: 'tour_2', step: '2 / 6',
      fn: () => {
        window.dispatchEvent(new CustomEvent('abf-tour', { detail: { device: 'kindle' } }));
        setView('layout');
      },
    },
    {
      delay: 5200, cap: 'tour_3', step: '3 / 6',
      fn: () => {
        window.dispatchEvent(new CustomEvent('abf-tour', { detail: { device: 'ipad', verticalRL: true } }));
        setView('layout');
      },
    },
    {
      delay: 7800, cap: 'tour_4', step: '4 / 6',
      fn: () => {
        window.dispatchEvent(new CustomEvent('abf-tour', { detail: { format: 'jacket', verticalRL: false } }));
        setView('cover');
      },
    },
    { delay: 10500, cap: 'tour_5', step: '5 / 6', fn: () => setView('proofread') },
    { delay: 13200, cap: 'tour_6', step: '6 / 6', fn: () => setView('preflight') },
    {
      delay: 15800, cap: 'tour_done', step: '6 / 6',
      fn: () => {
        setView('overview');
        timers.push(setTimeout(stopCinemaTour, 1400));
      },
    },
  ];

  script.forEach((s) => {
    timers.push(
      setTimeout(() => {
        if (!active) return;
        const cap = document.getElementById('director-caption');
        const stepEl = document.getElementById('director-step');
        if (cap) cap.textContent = t(s.cap);
        if (stepEl) stepEl.textContent = s.step;
        s.fn();
      }, s.delay),
    );
  });

  toast(t('tour_started'), '#F04438');
}

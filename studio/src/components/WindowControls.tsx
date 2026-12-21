// 无边框窗口的标题栏控件：最小化 / 最大化·还原 / 关闭（Tauri 走原生窗口 API，浏览器里仅切换图标态）。
import { useEffect, useState } from 'react';
import { isTauri } from '../ipc';
import { useStudio } from '../state/store';

async function currentWindow() {
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  return getCurrentWindow();
}

export function WindowControls() {
  const { t } = useStudio();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    let alive = true;
    let unlisten: (() => void) | undefined;
    void (async () => {
      const win = await currentWindow();
      const m = await win.isMaximized();
      if (alive) setMaximized(m);
      unlisten = await win.onResized(async () => {
        const v = await win.isMaximized();
        if (alive) setMaximized(v);
      });
    })();
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  async function act(kind: 'min' | 'max' | 'close') {
    if (!isTauri()) {
      if (kind === 'max') setMaximized((v) => !v);
      return;
    }
    const win = await currentWindow();
    if (kind === 'min') await win.minimize();
    else if (kind === 'max') await win.toggleMaximize();
    else await win.close();
  }

  const maxLabel = maximized ? t('win_restore') : t('win_max');

  return (
    <div className="window-controls" role="group" aria-label={t('win_group')}>
      <button className="win-btn" aria-label={t('win_min')} title={t('win_min')} onClick={() => void act('min')}>
        <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" aria-hidden="true">
          <path d="M2.5 7h9" />
        </svg>
      </button>
      <button className="win-btn" aria-label={maxLabel} title={maxLabel} onClick={() => void act('max')}>
        {maximized ? (
          <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <rect x="2.5" y="4.5" width="7" height="7" rx="1.2" />
            <path d="M4.5 4.5v-1a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1" />
          </svg>
        ) : (
          <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <rect x="2.5" y="2.5" width="9" height="9" rx="1.5" />
          </svg>
        )}
      </button>
      <button className="win-btn win-close" aria-label={t('win_close')} title={t('win_close')} onClick={() => void act('close')}>
        <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" aria-hidden="true">
          <path d="M3 3l8 8M11 3l-8 8" />
        </svg>
      </button>
    </div>
  );
}

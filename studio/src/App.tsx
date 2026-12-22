import { isTauri } from './ipc';
import appIcon from '../src-tauri/icons/128x128.png';
import { useStudio } from './state/store';
import { QuickMode } from './components/QuickMode';
import { StudioMode } from './components/StudioMode';

export function App({ onPublish }: { onPublish?: () => void } = {}) {
  const { mode, setMode, error, setError } = useStudio();

  return (
    <div className="abf-app">
      <header className="abf-topbar" data-tauri-drag-region>
        <div className="abf-brand">
          <img className="abf-logo" src={appIcon} alt="" aria-hidden="true" />
          <div>
            <h1>AutoBookForge Studio</h1>
            <p className="abf-sub">M2 工作台 · 智能出版流水线</p>
          </div>
        </div>

        <nav className="abf-modes" role="tablist" aria-label="工作模式">
          <button
            role="tab"
            aria-selected={mode === 'quick'}
            className={mode === 'quick' ? 'active' : ''}
            onClick={() => setMode('quick')}
          >
            Quick 向导
          </button>
          <button
            role="tab"
            aria-selected={mode === 'studio'}
            className={mode === 'studio' ? 'active' : ''}
            onClick={() => setMode('studio')}
          >
            Studio 工作台
          </button>
        </nav>

        <span className={`abf-env ${isTauri() ? 'native' : 'web'}`} title="当前运行环境">
          {isTauri() ? 'Tauri 原生' : '浏览器 Mock'}
        </span>
        {onPublish && <button type="button" className="switch-workspace" onClick={onPublish}>出版工作台</button>}
      </header>

      {error && (
        <div className="abf-error" role="alert">
          <span>{error}</span>
          <button onClick={() => setError(null)} aria-label="关闭">×</button>
        </div>
      )}

      <main className="abf-main">
        {mode === 'quick' ? <QuickMode /> : <StudioMode />}
      </main>
    </div>
  );
}

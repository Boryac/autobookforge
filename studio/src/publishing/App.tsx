// 工作台外壳：Obsidian 导航轨 + 暖石上下文栏 + 纯白画布（与高保真原型三层结构对齐）。
import { useEffect, useRef, useState } from 'react';
import { useStudio, type Toast, type ViewName } from './state/store';
import { OverviewContext, OverviewCanvas } from './components/views/Overview';
import { LayoutContext, LayoutCanvas } from './components/views/LayoutStudio';
import { CoverContext, CoverCanvas } from './components/views/CoverForge';
import { ProofreadContext, ProofreadCanvas } from './components/views/Proofread';
import { PreflightContext, PreflightCanvas } from './components/views/Preflight';
import { AssetsContext, AssetsCanvas } from './components/views/Assets';
import { SettingsContext, SettingsCanvas, openShortcutSettings, useCommandShortcutBindings } from './components/views/Settings';
import { COMMAND_REGISTRY, describeCommand, resolveShortcut, type CommandId } from './core/commandRegistry';
import { CommandPalette } from './components/CommandPalette';
import { WindowControls } from './components/WindowControls';
import { startCinemaTour, stopCinemaTour, isTourActive } from './components/cinema';
import { Help, Search, Settings } from './components/icons';
import { api } from './ipc';
import { SAMPLES } from './samples';
import { APP_VERSION } from './appInfo';
import appIcon from '../../src-tauri/icons/128x128.png';
import type { I18nKey } from './i18n';

type NavBadge = 'proofread' | 'preflight';

const NAV_ITEMS: Array<{ view: ViewName; i18n: I18nKey; badge?: NavBadge; svg: JSX.Element }> = [
  {
    view: 'overview', i18n: 'nav_overview',
    svg: <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"><rect x="3" y="3" width="18" height="18" rx="4" /><path d="M7 14l3-3 3 2 4-5" /></svg>,
  },
  {
    view: 'layout', i18n: 'nav_layout',
    svg: <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"><path d="M4 5h16M4 10h10M4 15h14M4 20h8" /><path d="M18 11v6M15 14h6" /></svg>,
  },
  {
    view: 'cover', i18n: 'nav_cover',
    svg: <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"><path d="M12 3a9 9 0 0 0 0 18h1.5a2.5 2.5 0 0 0 0-5H12a2 2 0 0 1 0-4h4.5A4.5 4.5 0 0 0 21 7.5 4.5 4.5 0 0 0 16.5 3H12z" /><circle cx="7.5" cy="10.5" r="1" /><circle cx="10.5" cy="7.5" r="1" /><circle cx="15" cy="7.5" r="1" /></svg>,
  },
  {
    view: 'proofread', i18n: 'nav_proofread', badge: 'proofread',
    svg: <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"><circle cx="12" cy="12" r="9" /><path d="M9 12l2 2 4-4" /></svg>,
  },
  {
    view: 'preflight', i18n: 'nav_preflight', badge: 'preflight',
    svg: <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" /><path d="M9 12l2 2 4-4" /></svg>,
  },
  {
    view: 'assets', i18n: 'nav_assets',
    svg: <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" /></svg>,
  },
];

const SHOW_VIEW_SHORTCUT = new Map((Object.keys(COMMAND_REGISTRY) as CommandId[]).flatMap(id => {
  const view = describeCommand(id).view;
  return view ? [[view, id] as const] : [];
}));

const MODAL_BLUR_MS = 450;

export function App({ onPrepare }: { onPrepare?: () => void } = {}) {
  const {
    view, setView, t, ast, busy, toast, dismissToast, forge, closeForge, toasts,
    proof, pfReport, statusNote, original, runProofread, runPreflight, setLayout, importBook,
  } = useStudio();
  const wsRef = useRef<HTMLDivElement>(null);
  const navListRef = useRef<HTMLDivElement>(null);
  const [cmdOpen, setCmdOpen] = useState(false);
  const shortcuts = useCommandShortcutBindings();
  const showShortcut = (id: CommandId | undefined) => id ? shortcuts[id]?.replace('Primary+', 'Ctrl/⌘+') : undefined;
  const [pill, setPill] = useState({ top: 10, hidden: false });
  // 覆盖层关闭后保留短暂模糊，配合 0.45s 的过渡。
  const [overlayOpen, setOverlayOpen] = useState(false);

  const overlayVisible = cmdOpen || forge.open;
  useEffect(() => {
    if (overlayVisible) {
      setOverlayOpen(true);
      return;
    }
    const id = setTimeout(() => setOverlayOpen(false), MODAL_BLUR_MS);
    return () => clearTimeout(id);
  }, [overlayVisible]);

  // 书稿载入后自动跑一遍校对与体检，导航徽标与各视图即刻有数据。
  const scannedFor = useRef<typeof original>(null);
  useEffect(() => {
    if (!original || scannedFor.current === original) return;
    scannedFor.current = original;
    void runProofread();
    void runPreflight();
  }, [original, runProofread, runPreflight]);

  // 首次启动无书稿时自动载入内置示例：打开即见真实引擎产出。
  const booted = useRef(false);
  useEffect(() => {
    if (booted.current) return;
    booted.current = true;
    if (!ast) void importBook(() => api.ingestSample(SAMPLES[0].id), SAMPLES[0].title);
  }, [ast, importBook]);

  // 镜头导览对排版令牌的全局调度（不依赖排版视图是否挂载）。
  useEffect(() => {
    function onTour(e: Event) {
      const d = (e as CustomEvent).detail ?? {};
      if (d.device) setLayout({ device: d.device });
      if (d.verticalRL !== undefined) setLayout({ verticalRL: d.verticalRL });
    }
    window.addEventListener('abf-tour', onTour);
    return () => window.removeEventListener('abf-tour', onTour);
  }, [setLayout]);

  useEffect(() => {
    const btn = navListRef.current?.querySelector<HTMLElement>(`.nav-btn[data-view="${view}"]`);
    setPill(view === 'settings' ? { top: 10, hidden: true } : { top: (btn?.offsetTop ?? 0) + 10, hidden: false });
  }, [view]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.defaultPrevented || e.isComposing || e.key === 'Process') return;
      if (e.key === 'Escape') {
        setCmdOpen(false);
        closeForge();
        stopCinemaTour();
        return;
      }
      const command = resolveShortcut(e, { hasBook: Boolean(ast), busy, paletteOpen: cmdOpen || forge.open }, shortcuts);
      if (command) {
        const target = describeCommand(command).view;
        if (command === 'palette_open') {
          e.preventDefault();
          setCmdOpen(true);
        } else if (target) {
          e.preventDefault();
          setView(target);
        }
        return;
      }
      const el = document.activeElement;
      if (isTourActive() && e.key === ' ' && !el?.closest('input,textarea,select,[contenteditable],[role="textbox"]')) e.preventDefault();
    }
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [ast, busy, cmdOpen, forge.open, shortcuts, setView, closeForge]);

  function renderContext() {
    switch (view) {
      case 'overview': return <OverviewContext />;
      case 'layout': return <LayoutContext />;
      case 'cover': return <CoverContext />;
      case 'proofread': return <ProofreadContext />;
      case 'preflight': return <PreflightContext />;
      case 'assets': return <AssetsContext />;
      case 'settings': return <SettingsContext />;
    }
  }

  function renderCanvas() {
    switch (view) {
      case 'overview': return <OverviewCanvas />;
      case 'layout': return <LayoutCanvas />;
      case 'cover': return <CoverCanvas />;
      case 'proofread': return <ProofreadCanvas />;
      case 'preflight': return <PreflightCanvas />;
      case 'assets': return <AssetsCanvas />;
      case 'settings': return <SettingsCanvas />;
    }
  }

  const pendingProof = proof.filter((x) => x.status === 'Proposed').length;
  const pfIssues = pfReport ? pfReport.summary.errors + pfReport.summary.warns : 0;
  const badgeCount: Record<NavBadge, number> = { proofread: pendingProof, preflight: pfIssues };

  const statusLeft = busy
    ? t('shell_status_busy')
    : statusNote
      ? t(statusNote.key, statusNote.vars)
      : ast
        ? t('shell_status_book', { title: ast.title, ch: ast.chapters.length, words: ast.word_count.toLocaleString() })
        : t('shell_status_idle');

  return (
    <>
      <div className="stage-wrap">
        <div className={`workstation ${overlayOpen ? 'modal-blurred' : ''}`} id="workstation" ref={wsRef}>
          <div className="camera-scanline" id="camera-scanline" />
          <svg id="sightline-svg" aria-hidden="true">
            <defs>
              <linearGradient id="sightlineGrad" x1="0%" y1="0%" x2="100%" y2="0%">
                <stop offset="0%" stopColor="#F04438" stopOpacity="0.1" />
                <stop offset="50%" stopColor="#F04438" stopOpacity="1" />
                <stop offset="100%" stopColor="#FF9E8A" stopOpacity="0.9" />
              </linearGradient>
            </defs>
          </svg>

          {/* LAYER 1: OBSIDIAN NAVIGATION RAIL */}
          <aside className="nav-rail" aria-label="Primary Navigation" data-tauri-drag-region>
            <button type="button"
              className="brand-logo"
              title="AutoBookForge"
              aria-label="AutoBookForge"
              onClick={() => {
                setView('overview');
                toast(`autobookforge ${APP_VERSION} — Desktop Publishing Workstation`, '#F04438');
              }}
            >
              <img src={appIcon} alt="" aria-hidden="true" />
            </button>

            <nav className="nav-list" ref={navListRef}>
              <div className="nav-pill" id="nav-pill" style={{ top: pill.top, opacity: pill.hidden ? 0 : 1 }} />
              {NAV_ITEMS.map(item => (
                <button
                  key={item.view}
                  className={`nav-btn ${view === item.view ? 'active' : ''}`}
                  data-view={item.view}
                  aria-label={t(item.i18n)}
                  onClick={() => setView(item.view)}
                >
                  {item.svg}
                  {item.badge && badgeCount[item.badge] > 0 && <span className="nav-badge" id={`badge-${item.badge}`} />}
                  <span className="nav-tooltip">
                    <span>{t(item.i18n)}</span> {showShortcut(SHOW_VIEW_SHORTCUT.get(item.view)) && <kbd>{showShortcut(SHOW_VIEW_SHORTCUT.get(item.view))}</kbd>}
                  </span>
                </button>
              ))}
            </nav>

            <div className="nav-bottom">
              <button className="nav-btn" aria-label={t('shell_shortcuts')} onClick={() => { openShortcutSettings(); setView('settings'); }}>
                <Help />
                <span className="nav-tooltip"><span>{t('shell_shortcuts')}</span></span>
              </button>

              <button className="avatar-btn" title="Editorial Director" onClick={() => toast(t('shell_profile_toast'), '#111113')}>
                林
              </button>

              <button
                className="nav-btn"
                id="nav-settings"
                data-view="settings"
                aria-label={t('nav_settings')}
                onClick={() => setView('settings')}
              >
                <Settings />
                <span className="nav-tooltip"><span>{t('nav_settings')}</span>{showShortcut('cmd_go_settings') && <kbd>{showShortcut('cmd_go_settings')}</kbd>}</span>
              </button>
            </div>
          </aside>

          {/* LAYER 2: WARM STONE CONTEXT PANEL */}
          <section className="context-panel" data-tauri-drag-region>
            <div className="context-scroll" id="context-content" data-tauri-drag-region>
              <div className="view-pane active" key={view} data-tauri-drag-region>{renderContext()}</div>
            </div>
          </section>

          {/* LAYER 3: PURE WHITE + GLASS CONTENT CANVAS */}
          <main className="canvas-shell">
            <header className="top-bar" data-tauri-drag-region="deep">
              <button className="search-trigger" onClick={() => setCmdOpen(true)}>
                <Search />
                <span>{t('shell_search')}</span>
                {showShortcut('palette_open') && <kbd>{showShortcut('palette_open')}</kbd>}
              </button>

              <div className="top-actions">
                <button className="glass-pill tour-btn" onClick={() => startCinemaTour(setView, toast, (k) => t(k))}>
                  <span className="tour-dot" />
                  <span>{t('shell_tour')}</span>
                </button>

                {onPrepare && <button type="button" className="glass-pill" onClick={onPrepare}>导入与清洗</button>}
                <WindowControls />
              </div>
            </header>

            <div className="canvas-body" id="canvas-body">
              <div className="view-pane active" key={view}>{renderCanvas()}</div>
            </div>

            <footer className="status-bar" id="status-bar">
              <div>
                <span className="status-dot" />
                <span id="status-left">{statusLeft}</span>
              </div>
              <div id="status-right">{t('shell_status_right')}</div>
            </footer>
          </main>
        </div>
      </div>

      {/* 锻造流水线弹窗 */}
      <div
        className={`glass-overlay ${forge.open ? 'open' : ''}`}
        onClick={(e) => { if (e.target === e.currentTarget) closeForge(); }}
      >
        <div className="forge-modal">
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 16 }}>
            <div>
              <div style={{ fontSize: 16, fontWeight: 700 }}>{forge.title}</div>
              <div style={{ fontSize: 12, color: '#A1A1AA', marginTop: 2 }}>{t('shell_forge_sub')}</div>
            </div>
            <div className="mono" style={{ fontSize: 22, fontWeight: 700, color: '#F04438' }}>{forge.pct}%</div>
          </div>
          <div style={{ height: 6, background: 'rgba(255,255,255,0.12)', borderRadius: 99, overflow: 'hidden', marginBottom: 16 }}>
            <div style={{ height: '100%', width: `${forge.pct}%`, background: 'linear-gradient(90deg,#F04438,#FF8A65,#12B76A)', transition: 'width 0.35s var(--ease-expo)' }} />
          </div>
          <div
            className="mono"
            ref={(el) => { if (el) el.scrollTop = el.scrollHeight; }}
            style={{ fontSize: 11.5, lineHeight: 1.8, color: '#D4D4D8', background: 'rgba(0,0,0,0.42)', padding: '12px 14px', borderRadius: 10, height: 145, overflowY: 'auto', border: '1px solid rgba(255,255,255,0.08)' }}
          >
            {forge.logs.map((l, i) => (
              <div key={i} style={l.startsWith('[done]') ? { color: '#12B76A' } : l.startsWith('[error]') ? { color: '#F04438' } : undefined}>{l}</div>
            ))}
          </div>
          <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 16 }}>
            <button className="btn-vermilion" onClick={closeForge} style={{ padding: '8px 18px', fontSize: 12.5 }}>{t('shell_done')}</button>
          </div>
        </div>
      </div>

      {/* 镜头导览 HUD（cinema.ts 直接更新内部元素） */}
      <div className="director-hud" id="director-hud">
        <span className="tour-dot" />
        <span id="director-caption" style={{ fontSize: 12.5, fontWeight: 600 }} />
        <span id="director-step" className="mono" style={{ fontSize: 11, color: '#A1A1AA' }} />
        <button
          id="director-stop"
          onClick={() => stopCinemaTour()}
          style={{ background: 'rgba(255,255,255,0.14)', color: '#fff', border: 'none', borderRadius: 99, padding: '4px 12px', fontSize: 11, fontWeight: 600, cursor: 'pointer' }}
        >
          {t('shell_stop')}
        </button>
      </div>

      <CommandPalette open={cmdOpen} onClose={() => setCmdOpen(false)} />

      <div className="toast-stack" id="toast-stack">
        {toasts.map((x) => <ToastItem key={x.id} item={x} dismiss={dismissToast} />)}
      </div>
    </>
  );
}

const TOAST_TTL_MS = 2800;
const TOAST_FADE_MS = 360;

function ToastItem({ item, dismiss }: { item: Toast; dismiss: (id: number) => void }) {
  const [leaving, setLeaving] = useState(false);
  useEffect(() => {
    const a = setTimeout(() => setLeaving(true), TOAST_TTL_MS);
    const b = setTimeout(() => dismiss(item.id), TOAST_TTL_MS + TOAST_FADE_MS);
    return () => {
      clearTimeout(a);
      clearTimeout(b);
    };
  }, [item.id, dismiss]);
  return (
    <div className={`toast-item ${leaving ? 'leaving' : ''}`}>
      <span style={{ width: 8, height: 8, borderRadius: '50%', background: item.accent, boxShadow: `0 0 10px ${item.accent}`, flexShrink: 0 }} />
      <span>{item.msg}</span>
    </div>
  );
}

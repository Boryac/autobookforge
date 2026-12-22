// 模块 3：封面与视觉工坊。上下文 = 成本路由 / 网格 / 美术指导 / 色板 / 装帧组件；
// 画布 = 护封 mockup（引擎卷首纹样作封面画，引擎配色驱动纸张 / 墨色 / 印章）。
import { useEffect, useMemo, useRef, useState } from 'react';
import { useStudio } from '../../state/store';
import { api } from '../../ipc';
import { ArrowRight, Contrast, Droplet } from '../icons';
import { stagger } from '../stagger';
import { useCachedResource } from '../useCachedResource';
import { createLocalStore } from '../useLocalStore';
import type { I18nKey } from '../../i18n';
import type { VisualPreviewDto } from '../../types';

type CoverFormat = 'ebook' | 'audio' | 'jacket' | 'promo';
type CoverGrid = '3x4' | 'golden' | 'modular';

/** 封面工坊的展示态（不参与构建）：输出比例、参考网格。上下文栏与画布共享。 */
interface CoverUi {
  format: CoverFormat;
  grid: CoverGrid;
  showGrid: boolean;
  /** 最近一次色板切换：画布据此在护封上播放墨晕。 */
  ripple: { color: string; key: number } | null;
}

const coverStore = createLocalStore<CoverUi>({ format: 'jacket', grid: '3x4', showGrid: true, ripple: null });

const ROUTING = ['L0', 'L1', 'L2'] as const;

const GRIDS: Array<{ key: CoverGrid; label: I18nKey }> = [
  { key: '3x4', label: 'cov_grid_3x4' },
  { key: 'golden', label: 'cov_grid_golden' },
  { key: 'modular', label: 'cov_grid_modular' },
];

/** 美术指导 → 引擎题材关键词（abf-visual 按关键词映射母题与字体气质）。 */
const ART_DIRECTIONS: Array<{ genre: string; label: I18nKey }> = [
  { genre: '仙侠', label: 'cov_art_landscape' },
  { genre: '言情', label: 'cov_art_floral' },
  { genre: '悬疑', label: 'cov_art_minimal' },
  { genre: '诗词', label: 'cov_art_botanical' },
  { genre: '商务', label: 'cov_art_geometric' },
];

const FORMATS: Array<{ key: CoverFormat; label: I18nKey }> = [
  { key: 'ebook', label: 'cov_fmt_ebook' },
  { key: 'audio', label: 'cov_fmt_audio' },
  { key: 'jacket', label: 'cov_fmt_jacket' },
  { key: 'promo', label: 'cov_fmt_promo' },
];

/** 引擎内置配色（背景 / 前景 / 强调色），与 abf-visual `CoverPalette::from_index` 的顺序一致。 */
const ENGINE_PALETTES: Array<[string, string, string, I18nKey]> = [
  ['#1f2a37', '#f5efe1', '#c9a227', 'pal_0'],
  ['#f6f0e4', '#3b3226', '#8c5a3c', 'pal_1'],
  ['#0f172a', '#e2e8f0', '#38bdf8', 'pal_2'],
  ['#2d1b2e', '#f3e8ee', '#e07a5f', 'pal_3'],
  ['#10231a', '#e6f2e9', '#7fae8b', 'pal_4'],
  ['#26201a', '#efe6d8', '#b38b59', 'pal_5'],
];

const CHARS_PER_PAGE = 700;
const SPINE_MM_PER_PAGE = 0.0525;
const SPINE_TITLE_MAX = 9;
const FRONT_TITLE_MAX = 8;
const BLURB_MAX = 110;

const chars = (s: string) => Array.from(s);
const clip = (s: string, n: number) => (chars(s).length > n ? `${chars(s).slice(0, n).join('')}…` : s);

/** WCAG 相对亮度与对比度。 */
function luminance(hex: string): number {
  const n = parseInt(hex.slice(1), 16);
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** 让引擎 SVG 以「裁切填满」方式铺满封面区域（引擎默认等比留边）。 */
function fitCover(svg: string): string {
  return svg.replace(/preserveAspectRatio="[^"]*"/, 'preserveAspectRatio="xMidYMid slice"');
}

/** 引擎视觉预览：封面 / 卷首 / 章头 SVG + 样式表。 */
function useVisualPreview(title: string, genre: string | null, palette: number) {
  const scope = JSON.stringify(['cover-art', title, genre, palette]);
  const result = useCachedResource(scope, async (): Promise<{ scope: string; preview: VisualPreviewDto | null }> => {
    try { return { scope, preview: await api.visualPreview(title, genre, palette) }; }
    catch { return { scope, preview: null }; }
  });
  return { preview: result?.scope === scope ? result.preview : null, pending: result?.scope !== scope };
}

function Seal({ lines, style }: { lines: string[]; style?: React.CSSProperties }) {
  return (
    <div className="seal-stamp" style={style}>
      {lines.map((l, i) => (
        <span key={i}>
          {l}
          {i < lines.length - 1 && <br />}
        </span>
      ))}
    </div>
  );
}

export function CoverContext() {
  const { t, lang, ast, options, setOptions, toast } = useStudio();
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [cover, setCover] = coverStore.use();
  const { preview, pending } = useVisualPreview(ast?.title ?? '', options.art_direction, options.palette);

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('cov_title')}</h1>
        <div className="panel-subtitle">{t('cov_sub')}</div>
      </div>

      <div className="stagger-item" style={stagger(1, { marginTop: 14 })}>
        <div style={{ fontSize: 11.5, fontWeight: 700, marginBottom: 6 }}>{t('cov_routing')}</div>
        <div className="seg-group">
          {ROUTING.map((k) => (
            <button key={k} className={`seg-btn ${options.cost_tier === k ? 'active' : ''}`} onClick={() => { setOptions({ cost_tier: k }); toast(t('toast_routing', { v: `${k} ${k === 'L0' ? 'CC0' : k === 'L1' ? 'Hybrid' : 'Full AI'}` }), '#F04438'); }}>
              {k} {k === 'L0' ? 'CC0' : k === 'L1' ? 'Hybrid' : 'Full AI'}
            </button>
          ))}
        </div>
      </div>

      <div className="stagger-item" style={stagger(2, { marginTop: 14 })}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
          <span style={{ fontSize: 11.5, fontWeight: 700 }}>{t('cov_grid')}</span>
          <button className={`toggle-switch ${cover.showGrid ? 'on' : ''}`} style={{ transform: 'scale(0.82)' }} role="switch" aria-checked={cover.showGrid} aria-label={t('cov_grid')} onClick={() => setCover({ showGrid: !cover.showGrid })} />
        </div>
        <div className="seg-group">
          {GRIDS.map((g) => (
            <button key={g.key} className={`seg-btn ${cover.grid === g.key ? 'active' : ''}`} onClick={() => setCover({ grid: g.key, showGrid: true })}>{t(g.label)}</button>
          ))}
        </div>
      </div>

      <div className="stagger-item" style={stagger(3, { marginTop: 14 })}>
        <div style={{ fontSize: 11.5, fontWeight: 700, marginBottom: 6 }}>{t('cov_art')}</div>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
          {ART_DIRECTIONS.map((a) => (
            <button
              key={a.genre} type="button" aria-pressed={options.art_direction === a.genre}
              className={`tag-pill ${options.art_direction === a.genre ? 'active' : ''}`}
              style={{ justifyContent: 'center', padding: '8px 6px' }}
              onClick={() => { setOptions({ art_direction: a.genre }); toast(t('toast_motif', { g: t(a.label) }), '#F04438'); }}
            >
              {t(a.label)}
            </button>
          ))}
        </div>
      </div>

      <div className="stagger-item" style={stagger(4, { marginTop: 14 })}>
        <div style={{ fontSize: 11.5, fontWeight: 700, marginBottom: 6 }}>{t('cov_palette')}</div>
        <div className="palette-grid">
          {ENGINE_PALETTES.map(([bg, fg, accent, label], idx) => (
            <button key={label} type="button" className={`pal-card ${options.palette === idx ? 'active' : ''}`}
              aria-pressed={options.palette === idx} onClick={() => { setOptions({ palette: idx }); setCover({ ripple: { color: accent, key: Date.now() } }); }}>
              <span className="pal-swatch" aria-hidden><span style={{ flex: 2, background: bg }} /><span style={{ flex: 2, background: fg }} /><span style={{ flex: 1, background: accent }} /></span>
              {t(label)}
            </button>
          ))}
        </div>
      </div>

      <section className="stagger-item" aria-label={t('cov_asset_kit')} style={stagger(5, { marginTop: 14 })}>
        <h3 style={{ fontSize: 11.5, margin: '0 0 6px' }}>{t('cov_asset_kit')}</h3>
        {preview ? <>
          <p className="mono">{preview.sheet.motif}</p>
          <figure style={{ margin: '0 0 10px' }}>
            <div className="engine-art" style={{ height: 88 }} aria-hidden
              dangerouslySetInnerHTML={{ __html: preview.volume_opening_svg }} />
            <figcaption>{copy('卷首预览', 'Volume opening preview')}</figcaption>
          </figure>
          <figure style={{ margin: 0 }}>
            <div className="engine-art" style={{ height: 58 }} aria-hidden
              dangerouslySetInnerHTML={{ __html: preview.chapter_banner_svg }} />
            <figcaption>{t('cov_vol_opening')}</figcaption>
          </figure>
        </> : <p role="status">{pending
          ? copy('正在生成当前风格的预览。', 'Preparing artwork for the current direction.')
          : copy('当前风格的预览不可用。', 'Artwork for the current direction is unavailable.')}</p>}
      </section>
    </>
  );
}

export function CoverCanvas() {
  const { t, lang, ast, options, setView, busy, currentExportReport } = useStudio();
  const [cover, setCover] = coverStore.use();
  const { preview, pending } = useVisualPreview(ast?.title ?? '', options.art_direction, options.palette);
  const [tilting, setTilting] = useState(false);
  const stageRef = useRef<HTMLDivElement>(null);
  const mockRef = useRef<HTMLDivElement>(null);
  const hudRef = useRef<HTMLDivElement>(null);

  // 镜头导览的输出比例切换。
  useEffect(() => {
    function onTour(e: Event) {
      const d = (e as CustomEvent).detail;
      if (d?.format) setCover({ format: d.format });
    }
    window.addEventListener('abf-tour', onTour);
    return () => window.removeEventListener('abf-tour', onTour);
  }, [setCover]);

  // 纸张 / 墨色 / 印章色取自引擎配色。
  const [paper, ink, seal] = ENGINE_PALETTES[options.palette % ENGINE_PALETTES.length];
  const ratio = contrastRatio(ink, paper);
  const contrastLabel = ratio >= 7 ? t('cov_aaa') : ratio >= 4.5 ? t('cov_aa') : t('cov_low');
  const contrastColor = ratio >= 4.5 ? 'var(--emerald)' : 'var(--amber)';

  const title = ast?.title ?? 'AutoBookForge';
  const author = ast?.author ?? '';
  const enteredIsbn = ast?.isbn?.trim() || '';
  const visibleIsbn = enteredIsbn.length > 64
    ? enteredIsbn.slice(0, 64).replace(/[\uD800-\uDBFF]$/, '') + '…'
    : enteredIsbn;
  const titleChars = chars(title);
  const pages = Math.max(1, Math.ceil((ast?.word_count ?? 0) / CHARS_PER_PAGE));
  const spineMm = (pages * SPINE_MM_PER_PAGE).toFixed(1);

  // 封底简介：内容简介 → 书稿首段节选 → 引导文案。
  const blurb = useMemo(() => {
    const d = ast?.description?.trim();
    if (d) return { text: d, fromBody: false };
    const first = ast?.chapters.flatMap((c) => c.blocks).find((b) => b.kind === 'paragraph' && b.text.trim().length > 20)?.text ?? '';
    if (!first) return { text: t('cov_blurb_fallback'), fromBody: false };
    const c = chars(first);
    return { text: c.length > BLURB_MAX ? `${c.slice(0, BLURB_MAX).join('')}……` : first, fromBody: true };
  }, [ast, t]);
  const blurbMeta = ast?.subtitle ?? ast?.subject ?? '';

  function onMove(e: React.MouseEvent) {
    const stage = stageRef.current;
    const mock = mockRef.current;
    const hud = hudRef.current;
    if (!stage || !mock || !hud) return;
    const r = stage.getBoundingClientRect();
    const nx = (e.clientX - r.left) / r.width - 0.5;
    const ny = (e.clientY - r.top) / r.height - 0.5;
    mock.style.transform = `rotateY(${nx * 16}deg) rotateX(${-ny * 12}deg)`;
    hud.style.transform = `translate3d(${nx * -18}px, ${ny * -14}px, 30px)`;
  }

  function onLeave() {
    setTilting(false);
    if (mockRef.current) mockRef.current.style.transform = 'rotateY(0deg) rotateX(0deg)';
    if (hudRef.current) hudRef.current.style.transform = 'translate3d(0, 0, 0)';
  }

  function ripple(color: string) {
    const mock = mockRef.current;
    if (!mock) return;
    const el = document.createElement('div');
    el.className = 'ink-ripple';
    el.style.background = color;
    mock.appendChild(el);
    setTimeout(() => el.remove(), 820);
  }

  const rippleKey = cover.ripple?.key ?? 0;
  useEffect(() => {
    if (rippleKey) ripple(cover.ripple?.color ?? seal);
    // 仅在色板切换时触发。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rippleKey]);

  // 参考网格：护封按「封底 / 书脊 / 封面」的真实比例划分，其余比例按三等分。
  const verticals = cover.format === 'jacket' ? [15.1, 30.2, 45.3, 54.7, 69.8, 84.9] : [33.3, 66.7];
  const horizontals = cover.grid === 'golden' ? [38.2, 61.8] : cover.grid === 'modular' ? [20, 40, 60, 80] : [25, 50, 75];

  const gridLabel = GRIDS.find((g) => g.key === cover.grid)?.label ?? 'cov_grid_3x4';

  return (
    <>
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, flexWrap: 'wrap' })}>
        <div style={{ display: 'flex', gap: 6, background: 'rgba(17,17,19,0.05)', padding: 4, borderRadius: 10 }}>
          {FORMATS.map((f) => (
            <button key={f.key} className={`seg-btn ${cover.format === f.key ? 'active' : ''}`} style={{ padding: '6px 12px' }} onClick={() => setCover({ format: f.key })}>{t(f.label)}</button>
          ))}
        </div>
        <button type="button" className="btn-vermilion" style={{ padding: '8px 16px', fontSize: 12.5 }}
          disabled={busy || !ast} aria-describedby="cover-mockup-scope" onClick={event => setView('preflight', event.currentTarget)}>
          <ArrowRight /> {t('cov_export')}
        </button>
      </div>

      <p id="cover-mockup-scope" className="panel-subtitle">
        {t('cov_mockup_scope')}
      </p>
      <div className="mono stagger-item" style={stagger(1, { fontSize: 11, color: 'var(--slate-light)', marginTop: 10 })}>
        {t('cov_spec', { spine: spineMm, pages, grid: t(gridLabel) })}
      </div>

      <div
        className={`jacket-stage stagger-item ${tilting ? 'tilting' : ''}`}
        style={stagger(2)}
        ref={stageRef}
        onMouseMove={(e) => { if (!tilting) setTilting(true); onMove(e); }}
        onMouseLeave={onLeave}
      >
        <div className="wcag-hud" ref={hudRef}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, fontSize: 11.5, fontWeight: 700 }}>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}><Contrast size={14} /> {t('cov_wcag')}</span>
            <span className="mono" style={{ color: contrastColor }}>{ratio.toFixed(1)} : 1</span>
          </div>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, fontSize: 11, color: 'var(--slate)', marginTop: 7 }}>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}><Droplet size={14} /> {t('cov_motif')}</span>
            <span className="mono" style={{ color: seal }}>
              {preview ? preview.sheet.motif : (pending ? t('ov_awaiting') : lang === 'en' ? 'Unavailable' : '不可用')}
            </span>
          </div>
          <div className="mono" style={{ marginTop: 7, paddingTop: 7, borderTop: '1px solid var(--border)', display: 'flex', justifyContent: 'space-between', gap: 8, fontSize: 10.5 }}>
            <span style={{ color: contrastColor }}>{contrastLabel}</span>
            {preview && <span style={{ color: 'var(--slate)' }}>{t('cov_sheet_line', { lw: preview.sheet.line_weight, density: preview.sheet.density })}</span>}
          </div>
        </div>

        <div className={`jacket-mockup fmt-${cover.format}`} id="jacket-mockup" ref={mockRef} style={{ background: paper, color: ink }}>
          {cover.showGrid && (
            <svg className="cover-grid-overlay visible" width="100%" height="100%" aria-hidden="true">
              <g stroke="rgba(240,68,56,0.28)" strokeWidth="0.9" strokeDasharray="4 4">
                {verticals.map((x) => <line key={`v${x}`} x1={`${x}%`} y1="0" x2={`${x}%`} y2="100%" />)}
                {horizontals.map((y) => <line key={`h${y}`} x1="0" y1={`${y}%`} x2="100%" y2={`${y}%`} />)}
              </g>
            </svg>
          )}

          <div className="jacket-back" style={{ padding: '36px 26px 24px', display: 'flex', flexDirection: 'column', justifyContent: 'space-between' }}>
            <div>
              <div className="jacket-blurb" style={{ fontFamily: 'var(--font-serif)', fontSize: 12.5, lineHeight: 1.85 }}>
                {blurb.text}
              </div>
              {blurbMeta && <div style={{ fontSize: 10.5, lineHeight: 1.6, color: 'var(--slate)', marginTop: 12 }}>{blurbMeta}</div>}
            </div>
            <div style={{ display: 'flex', alignItems: 'flex-end', justifyContent: 'space-between' }}>
              <Seal lines={[titleChars.slice(0, 2).join(''), titleChars.slice(2, 4).join('')]} style={{ borderColor: seal, color: seal }} />
              <div style={{ textAlign: 'right', maxWidth: '68%', overflowWrap: 'anywhere' }}>
                <dl id="cover-isbn-metadata" className="mono" style={{ fontSize: 8.5, color: 'var(--slate)', margin: 0 }}>
                  <dt>{t('cov_isbn_metadata')}</dt>
                  <dd style={{ margin: 0 }}><bdi>{visibleIsbn || t('cov_no_isbn')}</bdi></dd>
                </dl>
                <small>{t('cov_no_barcode_mockup')}</small>
              </div>
            </div>
          </div>

          <div className="jacket-spine">
            <div className="spine-title" style={{ color: ink }}>{clip(title, SPINE_TITLE_MAX)}</div>
            <div style={{ writingMode: 'vertical-rl', fontSize: 11, color: 'var(--slate)', letterSpacing: '0.15em' }}>{author} 著</div>
            <Seal lines={[titleChars[0] ?? '书']} style={{ width: 20, height: 20, fontSize: 8, borderColor: seal, color: seal }} />
          </div>

          <div className="jacket-front">
            <div
              className="jacket-front-art engine-art"
              style={{ background: paper }}
              dangerouslySetInnerHTML={{ __html: preview ? fitCover(preview.volume_opening_svg) : '' }}
            />
            <div className="jacket-front-title" style={{ color: ink }}>{clip(title, FRONT_TITLE_MAX)}</div>
            <div style={{ position: 'absolute', top: 128, right: 68, writingMode: 'vertical-rl', fontFamily: 'var(--font-serif)', fontSize: 13, fontWeight: 700, color: ink, zIndex: 4, textShadow: '0 1px 8px #F6F3EC' }}>{author} 著</div>
            <Seal lines={author ? chars(author).slice(0, 2) : titleChars.slice(2, 4)} style={{ position: 'absolute', top: 26, left: 24, zIndex: 4, borderColor: seal, color: seal }} />
          </div>
        </div>
      </div>

      {blurb.fromBody && !ast?.description && (
        <div className="mono stagger-item" style={stagger(3, { fontSize: 11, color: 'var(--slate-light)', marginTop: 12 })}>{t('cov_blurb_hint')}</div>
      )}

      {preview && (
        <div className="mono stagger-item" style={stagger(4, { fontSize: 11, color: 'var(--slate-light)', marginTop: 6 })}>
          {t('cov_style_sheet', { name: preview.sheet.name, motif: preview.sheet.motif, accent: preview.sheet.accent })}
          <span style={{ color: seal }}> ■</span>
          {currentExportReport ? ` • ${currentExportReport.cover ?? ''}` : ''}
        </div>
      )}
    </>
  );
}

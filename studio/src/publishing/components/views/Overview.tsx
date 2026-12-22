// 模块 1：项目总览。上下文栏 = 项目状态 / 书架；画布 = 快速锻造 + 章节遥测 + 书稿体检 BI + 模板。
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useStudio } from '../../state/store';
import { CountUp } from '../CountUp';
import { AlertTriangle, Bolt, Check, Clock, Flame } from '../icons';
import { stagger } from '../stagger';
import { SAMPLES } from '../../samples';
import { api, isTauri } from '../../ipc';
import { LocalPublicationWorkflow } from './LocalPublicationWorkflow';
import { ImportWizard } from './ImportWizard';
import { WorkspaceShelf } from './WorkspaceShelf';
import type { I18nKey } from '../../i18n';
import type { BookAst, BookBiReport } from '../../types';
import { EditorialInsights, type EditorialSignals, type MarketingSignals } from './EditorialInsights';
import { EntityIndexView } from './EntityIndexView';
import type { EntityIndex } from '../../core/entities';

type StudioBiReport = BookBiReport & { editorial?: EditorialSignals; marketing?: MarketingSignals; entity_index?: EntityIndex };

const SHELF_COLORS = [
  'linear-gradient(135deg,#271816,#7A2018)',
  'linear-gradient(135deg,#1A262B,#3E5E63)',
  'linear-gradient(135deg,#2B241A,#8C6432)',
  'linear-gradient(135deg,#1C1D24,#4A4E69)',
];

const TARGETS: Array<{ key: 'epub' | 'pdf' | 'web'; label: I18nKey }> = [
  { key: 'epub', label: 'tgt_epub' },
  { key: 'pdf', label: 'tgt_pdf' },
  { key: 'web', label: 'tgt_web' },
];

const TEMPLATES: Array<{ key: I18nKey; preset: 'classic' | 'simple' | 'business' | 'literary'; template: string; font: string; family: 'serif' | 'sans' | 'mono' }> = [
  { key: 'tpl_classical', preset: 'classic', template: 'masters-anthology', font: 'var(--font-serif)', family: 'serif' },
  { key: 'tpl_modern', preset: 'simple', template: 'minimal-sketch', font: 'var(--font-sans)', family: 'sans' },
  { key: 'tpl_mono', preset: 'business', template: 'programming-tutorial', font: 'var(--font-mono)', family: 'mono' },
  { key: 'tpl_light_novel', preset: 'literary', template: 'light-novel', font: 'var(--font-serif)', family: 'serif' },
];

const MAX_CHART_ROWS = 10;
const firstChars = (s: string, n: number) => Array.from(s).slice(0, n).join('');

/** 字数：千以下显示精确值，以上保留一位小数的 k。 */
function fmtWords(n: number): string {
  return n < 1000 ? String(n) : `${(n / 1000).toFixed(1)}k`;
}

interface ShelfItem {
  key: string;
  title: string;
  sub: string;
  short: string;
  right: string;
  pct: number;
  color: string;
  active: boolean;
  onClick: (el: HTMLElement) => void;
}

type SampleChoice = { sample: typeof SAMPLES[number]; opener: HTMLElement; current: () => boolean; loaded?: (book: BookAst) => void };

function useSampleOpening() {
  const { ast, options, dirty, busy, captureImportWorkspace, importBook, lang } = useStudio();
  const [choice, setChoice] = useState<SampleChoice | null>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const approved = choice?.current() ? choice : null;
  useLayoutEffect(() => { if (approved) cancel.current?.focus(); }, [approved]);
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  function close() {
    setChoice(null);
    approved?.opener.focus();
  }

  async function open(sample: typeof SAMPLES[number], loaded?: (book: BookAst) => void) {
    const result = await importBook(() => api.ingestSample(sample.id), sample.title);
    if (result) loaded?.(result);
  }

  function request(sample: typeof SAMPLES[number], opener: HTMLElement, loaded?: (book: BookAst) => void) {
    if (busy) return;
    const current = captureImportWorkspace(ast, options);
    if (!current()) return;
    if (dirty) setChoice({ sample, opener, current, loaded });
    else void open(sample, loaded);
  }

  return { request, confirmation: approved && <div role="group" aria-label={t('确认切换到示例书稿', 'Confirm switch to sample manuscript')}
    onKeyDown={event => { if (event.key === 'Escape') { event.stopPropagation(); close(); } }}>
    <p>{t(`打开「${approved.sample.title}」会替换当前工作稿及未保存的修改。原文件不变。`,
      `Opening “${approved.sample.title}” will replace the current draft and its unsaved changes. The original file is not modified.`)}</p>
    <button type="button" className="btn-secondary" ref={cancel} onClick={close}>{t('取消', 'Cancel')}</button>{' '}
    <button type="button" className="btn-vermilion" disabled={busy} onClick={() => {
      if (!approved.current()) return;
      close();
      void open(approved.sample, approved.loaded);
    }}>{t('替换为示例书稿', 'Replace with sample')}</button>
  </div> };
}

export function OverviewContext() {
  const { t, ast, options, setOptions, setView, toast, dirty, busy, proof } = useStudio();
  const sampleOpening = useSampleOpening();
  const words = ast?.word_count ?? 0;
  const chapters = ast?.chapters.length ?? 0;
  const decided = proof.length === 0 ? 100 : Math.round((proof.filter((x) => x.status !== 'Proposed').length / proof.length) * 100);

  // 书架：已载入的书稿置顶，其后为可直接导入的样例。
  const shelf: ShelfItem[] = [
    ...(ast
      ? [{
          key: 'loaded', title: ast.title, sub: `${t('ov_shelf_loaded')} · ${ast.source_kind.toUpperCase()}`,
          short: firstChars(ast.title, 2), right: String(chapters), pct: decided, color: SHELF_COLORS[0], active: true,
          onClick: (el: HTMLElement) => setView('layout', el),
        }]
      : []),
    ...SAMPLES.filter((s) => s.title !== ast?.title).map((s, idx) => ({
      key: s.id, title: s.title, sub: `${s.author} · ${t('ov_shelf_sample')}`,
      short: firstChars(s.title, 2), right: 'TXT', pct: 0,
      color: SHELF_COLORS[(idx + 1) % SHELF_COLORS.length], active: false,
      onClick: (el: HTMLElement) => sampleOpening.request(s, el),
    })),
  ];

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('ov_title')}</h1>
        <div className="panel-subtitle">{t('ov_active')}<strong>{ast?.title ?? '—'}</strong>{ast?.author ? ` (${ast.author})` : ''}</div>
      </div>

      <div className="obsidian-card stagger-item" style={stagger(1, { marginTop: 16 })}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          <span style={{ fontSize: 12, color: '#D4D4D8', fontWeight: 600 }}>{t('ov_status')}</span>
          <span className="mono" style={{ fontSize: 10.5, color: dirty ? '#F79009' : '#12B76A' }}>
            ● {ast ? (dirty ? t('ov_edited') : t('ov_ready')) : t('ov_awaiting')}
          </span>
        </div>
        <div className="metric-grid-2">
          <div>
            <div className="metric-big">{ast ? <CountUp value={words} /> : '—'}</div>
            <div className="metric-label">{t('ov_words_label')}</div>
          </div>
          <div>
            <div className="metric-big">{ast ? <CountUp value={chapters} /> : '—'}</div>
            <div className="metric-label">{t('ov_chapters_label')}</div>
          </div>
        </div>
        <div className="mono" style={{ marginTop: 14, paddingTop: 10, borderTop: '1px solid rgba(255,255,255,0.1)', fontSize: 11, color: '#A1A1AA' }}>
          {ast
            ? <>{t('ov_ir')}<span style={{ color: '#fff' }}>{ast.source_kind.toUpperCase()} · {ast.source_encoding ?? 'EPUB'}</span></>
            : <>{t('ov_last_compiled')}<span style={{ color: '#fff' }}>{t('ov_not_forged')}</span></>}
        </div>
      </div>

      <div className="stagger-item" style={stagger(2, { marginTop: 18 })}>
        <div style={{ fontSize: 12, fontWeight: 700, marginBottom: 8 }}>{t('ov_targets')}</div>
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          {TARGETS.map(({ key, label }) => (
            <button
              key={key}
              className={`tag-pill ${options.formats.includes(key) ? 'active' : ''}`}
              onClick={() => {
                const on = !options.formats.includes(key);
                setOptions({ formats: on ? [...options.formats, key] : options.formats.filter((f) => f !== key) });
                toast(t(on ? 'toast_target_on' : 'toast_target_off', { label: t(label) }), '#F04438');
              }}
            >
              {t(label)}
            </button>
          ))}
        </div>
      </div>

      <div className="stagger-item" style={stagger(3, { marginTop: 16, display: 'flex', flexDirection: 'column', gap: 4 })}>
        {shelf.map((p) => (
          <div
            key={p.key}
            className={`project-item ${p.active ? 'active' : ''}`}
            style={busy && !p.active ? { opacity: 0.55, pointerEvents: 'none' } : undefined}
            role="button" tabIndex={busy && !p.active ? -1 : 0} aria-disabled={busy && !p.active}
            onClick={(e) => p.onClick(e.currentTarget)}
            onKeyDown={e => {
              if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); p.onClick(e.currentTarget); }
            }}
          >
            <div className="mini-cover" style={{ background: p.color }}>{p.short}</div>
            <div style={{ flex: 1, minWidth: 0 }}>
              <div className="ellipsis" style={{ fontSize: 12.5, fontWeight: 700 }}>{p.title}</div>
              <div className="ellipsis" style={{ fontSize: 11, color: 'var(--slate-light)' }}>{p.sub}</div>
            </div>
            <div style={{ textAlign: 'right' }}>
              <div className="mono" style={{ fontSize: 11.5, fontWeight: 700 }}>{p.right}</div>
              <div className="prog-track"><div className="prog-fill" style={{ width: `${p.pct}%` }} /></div>
            </div>
          </div>
        ))}
      </div>

      {sampleOpening.confirmation}

      <div className="kpi-row-3 stagger-item" style={stagger(4)}>
        <div className="kpi-mini">
          <div style={{ fontSize: 10, color: 'var(--slate-light)' }}>{t('ov_kpi_words')}</div>
          <div className="mono" style={{ fontSize: 14, fontWeight: 700, marginTop: 3 }}>{ast ? fmtWords(words) : '—'}</div>
        </div>
        <div className="kpi-mini">
          <div style={{ fontSize: 10, color: 'var(--slate-light)' }}>{t('ov_kpi_blocks')}</div>
          <div className="mono" style={{ fontSize: 14, fontWeight: 700, marginTop: 3, color: 'var(--emerald)' }}>{ast?.total_blocks ?? '—'}</div>
        </div>
        <div className="kpi-mini">
          <div style={{ fontSize: 10, color: 'var(--slate-light)' }}>{t('ov_kpi_tier')}</div>
          <div className="mono" style={{ fontSize: 14, fontWeight: 700, marginTop: 3 }}>{options.cost_tier}</div>
        </div>
      </div>

      <button className="btn-secondary stagger-item" style={stagger(5, { marginTop: 14, width: '100%', fontSize: 12 })} onClick={(e) => setView('assets', e.currentTarget)}>
        {t('ast_title')} →
      </button>
    </>
  );
}

export function OverviewCanvas() {
  const { t, lang, ast, build, busy, options, setOptions, setView, setLayout, toast, proof, setProofSelectedId } = useStudio();
  const sampleOpening = useSampleOpening();
  const [sampleIdx, setSampleIdx] = useState(0);
  const [importedName, setImportedName] = useState<string | null>(null);
  const [report, setBi] = useState<{ ast: BookAst; report: StudioBiReport } | null>(null);
  const bi = report && report.ast === ast ? report.report : null;

  // 书稿变化时刷新 BI 体检（确定性统计，无模型）。
  useEffect(() => {
    let alive = true;
    if (!ast) {
      setBi(null);
      return;
    }
    api
      .bookBi(ast)
      .then((r) => { if (alive) setBi({ ast, report: r }); })
      .catch(() => { if (alive) setBi(null); });
    return () => { alive = false; };
  }, [ast]);

  const rows = useMemo(
    () =>
      (ast?.chapters ?? []).map((c, idx) => ({
        title: c.title,
        words: c.blocks.reduce((w, b) => w + Array.from(b.text).length, 0),
        pending: proof.filter((x) => x.patch.chapter_index === idx && x.status === 'Proposed').length,
      })),
    [ast, proof],
  );
  const maxWords = Math.max(1, ...rows.map((r) => r.words));

  function importNextSample(opener: HTMLElement) {
    const sample = SAMPLES[sampleIdx % SAMPLES.length];
    sampleOpening.request(sample, opener, book => {
      setSampleIdx(n => n + 1);
      setImportedName(book.title);
    });
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 14 })}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 18, fontWeight: 700 }}>
          <Bolt size={18} style={{ color: 'var(--vermilion)' }} /> {t('ov_quick_forge')}
        </div>
        <div className="glass-pill mono" style={{ fontSize: 11, height: 28, cursor: 'default' }}>
          <Clock size={12} /> {ast ? t('ov_ir_ready') : t('ov_awaiting')}
        </div>
      </div>

      <div className="glass-card stagger-item" style={stagger(1, { padding: 18 })}>
        <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 12 }}>{t('ov_qf_title')}</div>
        <div className="dropzone" id="ov-dropzone" role="button" tabIndex={busy ? -1 : 0} aria-disabled={busy} onClick={e => importNextSample(e.currentTarget)}
          onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); importNextSample(e.currentTarget); } }}>
          <div className="file-icons-row">
            {['TXT', 'MD', 'EPUB'].map((x) => <div className="file-badge-ico" key={x}>{x}</div>)}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 6, fontSize: 13, fontWeight: 600, color: 'var(--obsidian)' }}>
            {importedName && <Check size={14} style={{ color: 'var(--emerald)' }} />}
            {importedName ? t('ov_drop_ready', { name: importedName }) : (lang === 'en' ? 'Open a sample' : '打开示例书稿')}
          </div>
          <div style={{ fontSize: 11.5, color: 'var(--slate-light)', marginTop: 4 }}>{lang === 'en' ? 'Click to cycle through the included samples.' : '点击切换内置示例。'}</div>
        </div>
        {sampleOpening.confirmation}
        <ImportWizard />
        <WorkspaceShelf />
        {ast && <LocalPublicationWorkflow />}
        <button className="btn-vermilion" style={{ width: '100%', marginTop: 14, height: 44, fontSize: 14 }} disabled={busy || !ast || !isTauri()} onClick={() => void build()}>
          <Flame /> {t('ov_forge_cta')}
        </button>
        {!ast && <div style={{ fontSize: 11.5, color: 'var(--slate-light)', marginTop: 8, textAlign: 'center' }}>{t('ov_import_hint')}</div>}
      </div>

      <div className="glass-card stagger-item" style={stagger(2, { padding: '16px 18px', marginTop: 16 })}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
          <span style={{ fontSize: 13, fontWeight: 700 }}>{t('ov_telemetry')}</span>
          <span style={{ fontSize: 11, color: 'var(--slate-light)' }}>{t('ov_telemetry_hint')}</span>
        </div>
        {rows.length === 0 ? (
          <div style={{ fontSize: 12.5, color: 'var(--slate-light)', padding: '14px 0' }}>{t('ov_telemetry_empty')}</div>
        ) : (
          <div className="chapter-chart">
            {rows.slice(0, MAX_CHART_ROWS).map((r, idx) => (
              <div
                key={idx}
                className="ch-row"
                title={r.title}
                onClick={(e) => {
                  if (r.pending > 0) {
                    const first = proof.find((x) => x.patch.chapter_index === idx && x.status === 'Proposed');
                    if (first) setProofSelectedId(first.id);
                    setView('proofread', e.currentTarget);
                    toast(t('toast_jump_proof', { ch: r.title }), '#F04438');
                  } else {
                    setLayout({ chapterIdx: idx });
                    setView('layout', e.currentTarget);
                    toast(t('toast_open_layout', { ch: r.title }), '#111113');
                  }
                }}
              >
                <span className="mono ellipsis" style={{ fontSize: 11.5, color: 'var(--slate)' }}>Ch.{String(idx + 1).padStart(2, '0')}</span>
                <div className="ch-bar-bg">
                  <div className={`ch-bar-fill ${r.pending > 0 ? 'alert' : ''}`} style={{ width: `${Math.max(6, (r.words / maxWords) * 100)}%`, ['--i' as string]: idx }} />
                </div>
                <span className="mono" style={{ fontSize: 11, textAlign: 'right', color: r.pending > 0 ? 'var(--vermilion)' : 'var(--slate-light)', display: 'inline-flex', alignItems: 'center', justifyContent: 'flex-end', gap: 2 }}>
                  {fmtWords(r.words)}{r.pending > 0 && <AlertTriangle size={12} />}
                </span>
              </div>
            ))}
            {rows.length > MAX_CHART_ROWS && (
              <div className="mono" style={{ fontSize: 11, color: 'var(--slate-light)', textAlign: 'center', padding: '4px 0' }}>+{rows.length - MAX_CHART_ROWS}</div>
            )}
          </div>
        )}
      </div>

      {bi && (
        <div className="glass-card stagger-item" style={stagger(3, { padding: '16px 18px', marginTop: 16 })}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
            <span style={{ fontSize: 13, fontWeight: 700 }}>{t('ov_bi_title')}</span>
            <span className="mono" style={{ fontSize: 11, color: 'var(--slate-light)' }}>{bi.rhythm} · {bi.readability.toFixed(0)}/100</span>
          </div>
          <div className="bi-grid">
            {[
              { label: t('ov_bi_chars'), value: fmtWords(bi.total_chars) },
              { label: t('ov_bi_dialogue'), value: `${(bi.dialogue_ratio * 100).toFixed(1)}%` },
              { label: t('ov_bi_readability'), value: bi.readability.toFixed(0) },
              { label: t('ov_bi_repeated'), value: `${bi.repeated_paragraphs.length}` },
            ].map((m) => (
              <div key={m.label} className="bi-metric">
                <div className="mono" style={{ fontSize: 17, fontWeight: 700, color: 'var(--obsidian)' }}>{m.value}</div>
                <div style={{ fontSize: 11, color: 'var(--slate-light)', marginTop: 2 }}>{m.label}</div>
              </div>
            ))}
          </div>
          {bi.suggestions.length > 0 && (
            <div style={{ marginTop: 12, display: 'flex', flexDirection: 'column', gap: 6 }}>
              {bi.suggestions.slice(0, 3).map((s, i) => (
                <div key={i} style={{ display: 'flex', gap: 8, fontSize: 12, color: 'var(--slate)', lineHeight: 1.6 }}>
                  <span className="mono" style={{ fontSize: 10.5, color: 'var(--vermilion)', flexShrink: 0, marginTop: 2 }}>{s.kind}</span>
                  <span>{s.message}</span>
                </div>
              ))}
            </div>
          )}
          <EditorialInsights editorial={bi.editorial} marketing={bi.marketing} />
          {bi.entity_index && <EntityIndexView index={bi.entity_index} />}
        </div>
      )}

      <div className="stagger-item" style={stagger(4, { marginTop: 18 })}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
          <span style={{ fontSize: 14, fontWeight: 700 }}>{t('ov_templates')}</span>
          <button className="btn-secondary" style={{ padding: '4px 10px', fontSize: 11.5 }} onClick={(e) => setView('assets', e.currentTarget)}>{t('ov_more_assets')}</button>
        </div>
        <div className="tpl-grid">
          {TEMPLATES.map((tpl) => (
            <div
              key={tpl.key}
              className={`tpl-card ${options.template === tpl.template || (!options.template && options.preset === tpl.preset) ? 'active' : ''}`}
              onClick={() => {
                setOptions({ preset: tpl.preset, template: tpl.template });
                setLayout({ fontFamily: tpl.family });
                toast(t('toast_template', { name: t(tpl.key) }), '#F04438');
              }}
            >
              <div style={{ fontSize: 12, fontWeight: 700 }}>{t(tpl.key)}</div>
              <div className="tpl-thumb">
                <div style={{ background: '#fff', borderRadius: 3, padding: 4, fontSize: 8, fontFamily: tpl.font, color: 'var(--obsidian)' }}>{firstChars(t(tpl.key), 5)}</div>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 3, justifyContent: 'center' }}>
                  <div style={{ height: 3, background: 'rgba(17,17,19,0.22)', borderRadius: 2 }} />
                  <div style={{ height: 3, background: 'rgba(17,17,19,0.14)', borderRadius: 2, width: '80%' }} />
                  <div style={{ height: 3, background: 'rgba(240,68,56,0.35)', borderRadius: 2, width: '60%' }} />
                </div>
              </div>
            </div>
          ))}
        </div>
      </div>
    </>
  );
}

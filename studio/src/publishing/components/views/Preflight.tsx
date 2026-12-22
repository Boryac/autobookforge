// 模块 5：印前预检中心。上下文 = 得分卡 + 分类审计；画布 = 真实体检诊断 + 一键修复 + 签发。
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { supportsLocalExportFormats, useStudio } from '../../state/store';
import { api, isTauri } from '../../ipc';
import { ExportHistory } from './ExportHistory';
import { TrialEpubHandoff } from './TrialEpubHandoff';
import { NativeWholeBookHelp } from './NativeWholeBookHelp';
import { LocalPublicationWorkflow } from './LocalPublicationWorkflow';
import { ReaderCompatibility } from './ReaderCompatibility';
import { QualityDossierPanel } from './QualityDossierPanel';
import { downloadText } from '../../download';
import { findReplacementLocations } from '../../core/replacementLocations';
import { anchorOf, replayClass, shootSightline } from '../fx';
import { AlertTriangle, Bolt, Check, ShieldCheck } from '../icons';
import { stagger } from '../stagger';
import type { I18nKey } from '../../i18n';
import type { BookAst, BuildOptions, PreflightReport, Severity } from '../../types';

const CATEGORY: Record<string, I18nKey> = {
  'book.empty': 'pre_cat_structure',
  'meta.title': 'pre_cat_metadata',
  'meta.author': 'pre_cat_metadata',
  'encoding.replacement': 'pre_cat_font',
  'structure.empty_chapters': 'pre_cat_structure',
  'typography.long_paragraph': 'pre_cat_reading',
  'typography.heading_level': 'pre_cat_structure',
  'typography.halfwidth_punct': 'pre_cat_css',
  'license.tier': 'pre_cat_asset',
  'license.redline': 'pre_cat_asset',
};

/** 引擎检查项标题的本地化（详情与建议文案由引擎给出）。 */
const CHECK_LABEL: Record<string, I18nKey> = {
  'book.empty': 'pre_check_book_empty',
  'meta.title': 'pre_check_meta_title',
  'meta.author': 'pre_check_meta_author',
  'encoding.replacement': 'pre_check_encoding',
  'structure.empty_chapters': 'pre_check_empty_chapters',
  'typography.long_paragraph': 'pre_check_long_paragraph',
  'typography.heading_level': 'pre_check_heading_level',
  'typography.halfwidth_punct': 'pre_check_halfwidth_punct',
  'license.tier': 'pre_check_tier',
  'license.redline': 'pre_check_redline',
};

const TONE: Record<Severity, string> = { error: '#B42318', warn: '#B54708', info: '#B54708', ok: '#067647' };
const isIssue = (s: Severity) => s === 'error' || s === 'warn';
const MAX_STAGGER = 8;

export function PreflightContext() {
  const { t, ast, pfReport: report, options } = useStudio();
  const errors = report?.summary.errors ?? 0;
  const warns = report?.summary.warns ?? 0;
  const score = report ? (report.ready ? 100 - Math.min(2, warns * 0.6) : Math.max(90, 100 - errors * 2.5)) : 0;
  const ready = report?.ready ?? false;

  const grouped = new Map<string, boolean>();
  for (const c of report?.checks ?? []) {
    const name = t(CATEGORY[c.id] ?? 'pre_cat_reading');
    const ok = !isIssue(c.severity);
    grouped.set(name, grouped.has(name) ? grouped.get(name)! && ok : ok);
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('pre_title')}</h1>
        <div className="panel-subtitle">{t('pre_sub')}</div>
      </div>

      <div className="obsidian-card stagger-item" style={stagger(1, { marginTop: 16 })}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
          <span style={{ fontSize: 12, color: '#A1A1AA' }}>{t('pre_score')}</span>
          <span className="mono" style={{ fontSize: 11, color: ready ? '#12B76A' : '#F79009', textAlign: 'right' }}>
            {!report ? t('pre_not_run') : ready ? t('pre_ready') : t('pre_issues', { n: errors + warns })}
          </span>
        </div>
        <div className="mono" id="pf-score-num" style={{ fontSize: 36, fontWeight: 800, margin: '6px 0 12px', color: ready ? '#12B76A' : '#FFFFFF' }}>
          {report ? `${score.toFixed(1)}%` : '—'}
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3,1fr)', gap: 8, borderTop: '1px solid rgba(255,255,255,0.1)', paddingTop: 10 }}>
          <div><div className="mono" style={{ fontSize: 16, fontWeight: 700, color: '#F04438' }}>{errors}</div><div style={{ fontSize: 10, color: '#A1A1AA' }}>{t('pre_critical')}</div></div>
          <div><div className="mono" style={{ fontSize: 16, fontWeight: 700, color: '#F79009' }}>{warns}</div><div style={{ fontSize: 10, color: '#A1A1AA' }}>{t('pre_warnings')}</div></div>
          <div><div className="mono" style={{ fontSize: 16, fontWeight: 700, color: '#12B76A' }}>{report?.summary.ok ?? 0}/{report?.checks.length ?? 0}</div><div style={{ fontSize: 10, color: '#A1A1AA' }}>{t('pre_passed')}</div></div>
        </div>
      </div>

      <div className="stagger-item" style={stagger(2, { marginTop: 14 })}>
        {[...grouped.entries()].map(([name, ok]) => (
          <div className="audit-row" key={name}>
            <span style={{ fontWeight: 600 }}>{name}</span>
            <span className={ok ? 'pill-pass' : 'pill-warn'}>{ok ? t('pre_pass') : t('pre_warn')}</span>
          </div>
        ))}
        {!report && <div style={{ fontSize: 11.5, color: 'var(--slate-light)', padding: '8px 0' }}>{t('pre_run_hint')}</div>}
      </div>

      {ast && (
        <div className="stagger-item" style={stagger(3, { marginTop: 16 })}>
          <div className="mono" style={{ fontSize: 11, color: 'var(--slate)' }}>
            {t('pre_tier', {
              tier: options.cost_tier,
              mode: t(options.commercial ? 'pre_mode_commercial' : 'pre_mode_noncommercial'),
              colophon: t(options.colophon ? 'pre_colophon_on' : 'pre_colophon_off'),
            })}
          </div>
        </div>
      )}
    </>
  );
}

export function PreflightCanvas() {
  const { t, lang, ast, options, setOptions, pfReport, runPreflight, toast, buildCheckedDraft, fixPreflightDraft, busy, currentExportReport } = useStudio();
  const [filter, setFilter] = useState<'all' | 'issues'>('all');
  const [fixing, setFixing] = useState(false);
  const [repairChoice, setRepairChoice] = useState<{ source: BookAst; options: BuildOptions; report: PreflightReport } | null>(null);
  const repairOpener = useRef<HTMLButtonElement>(null);
  const repairCancel = useRef<HTMLButtonElement>(null);
  const preflightHeading = useRef<HTMLDivElement>(null);
  const currentRepair = repairChoice && repairChoice.source === ast && repairChoice.options === options && repairChoice.report === pfReport ? repairChoice : null;
  useLayoutEffect(() => {
    if (currentRepair) repairCancel.current?.focus();
    else if (repairChoice) {
      setRepairChoice(null);
      if (repairOpener.current && !repairOpener.current.disabled) repairOpener.current.focus();
      else preflightHeading.current?.focus();
    }
  }, [repairChoice, currentRepair]);
  const [locationScan, setLocationScan] = useState<{ source: BookAst; report: PreflightReport; result: ReturnType<typeof findReplacementLocations> } | null>(null);
  const currentLocations = locationScan && locationScan.source === ast && locationScan.report === pfReport ? locationScan.result : null;
  useEffect(() => { setLocationScan(null); }, [ast, pfReport]);
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [reportPending, setReportPending] = useState(false);
  const reportRequest = useRef<symbol | null>(null);
  useLayoutEffect(() => {
    setReportPending(false);
    return () => { reportRequest.current = null; };
  }, [ast, options]);

  // 进入视图或 AST / 选项变化时重跑体检（报告与导航徽标共用）。
  useEffect(() => {
    void runPreflight();
  }, [runPreflight]);

  function cancelRepair() {
    setRepairChoice(null);
    repairOpener.current?.focus();
  }

  async function autoFix(btn: HTMLElement) {
    if (!currentRepair || fixing || busy) return;
    cancelRepair();
    setFixing(true);
    replayClass(btn.closest('.glass-card'), 'scanning');
    shootSightline(anchorOf(btn), document.getElementById('pf-score-num'));
    try {
      await fixPreflightDraft();
    } finally {
      setFixing(false);
    }
  }

  const rep = pfReport;
  const supportedFormats = supportsLocalExportFormats(options.formats);
  const exportReady = !!rep?.ready && rep.summary.errors === 0 && supportedFormats
    && !(options.formats.includes('pdf') && options.pdf_book_endnotes && !rep.pdf_typst_on_path);
  const requestedFormats = options.formats.length
    ? options.formats.map(format => format === 'web' ? 'Web' : format.toUpperCase()).join(', ') : '—';
  const received = currentExportReport && supportedFormats ? options.formats.map(format => ({
    label: format === 'epub' ? 'EPUB' : 'PDF',
    path: format === 'epub' ? currentExportReport.epub : currentExportReport.pdf,
  })) : null;
  const historyDir = currentExportReport?.local_quality && options.local_quality ? currentExportReport.output_dir ?? options.out_dir : options.out_dir;
  const issueCount = rep ? rep.summary.errors + rep.summary.warns : 0;
  const checks = (rep?.checks ?? []).filter((c) => filter === 'all' || isIssue(c.severity));

  async function exportA11y() {
    if (!ast || reportRequest.current) return;
    const request = Symbol();
    reportRequest.current = request;
    setReportPending(true);
    try {
      const dto = await api.a11yReport(ast, options);
      if (reportRequest.current !== request) return;
      downloadText(`${ast.title || 'book'}-a11y.md`, dto.markdown, 'text/markdown;charset=utf-8');
      toast(t('toast_a11y_done', { passed: dto.report.passed, warn: dto.report.warnings, fail: dto.report.failures }), dto.report.compliant ? '#12B76A' : '#F04438');
    } catch (e) {
      if (reportRequest.current === request) toast(t('toast_export_fail', { msg: (e as Error).message }), '#F04438');
    } finally {
      if (reportRequest.current === request) {
        reportRequest.current = null;
        setReportPending(false);
      }
    }
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 14, gap: 10, flexWrap: 'wrap' })}>
        <div ref={preflightHeading} tabIndex={-1} style={{ fontSize: 19, fontWeight: 700 }}>{t('pre_diag')}</div>
        <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
          <button className={`tag-pill ${filter === 'all' ? 'active' : ''}`} onClick={() => setFilter('all')}>{t('pre_filter_all', { n: rep?.checks.length ?? 0 })}</button>
          <button className={`tag-pill ${filter === 'issues' ? 'active' : ''}`} onClick={() => setFilter('issues')}>{t('pre_filter_issues', { n: issueCount })}</button>
          <button className="btn-secondary" style={{ padding: '5px 12px', fontSize: 11.5, marginLeft: 4 }} disabled={!ast || reportPending} aria-busy={reportPending} onClick={() => void exportA11y()}>
            {t('pre_a11y')}
          </button>
        </div>
      </div>

      {!ast && (
        <div className="glass-card stagger-item" style={stagger(1, { padding: 20, fontSize: 12.5, color: 'var(--slate)' })}>{t('pre_import_first')}</div>
      )}

      {ast && !rep && <p className="panel-subtitle">{t('pre_run_hint')}</p>}
      {ast && rep?.ready && checks.length === 0 && (
        <div className="glass-card stagger-item" style={stagger(1, { padding: 26, textAlign: 'center', color: 'var(--emerald)', fontWeight: 700 })}>
          {t('pre_ready')}
        </div>
      )}

      {ast && rep && issueCount > 0 && <section className="glass-card" style={{ marginBottom: 10, padding: 12 }}
        aria-label={copy('草稿自动修复', 'Draft-wide automatic repair')}>
        <button type="button" ref={repairOpener} className="btn-secondary" disabled={fixing || busy}
          aria-expanded={!!currentRepair} aria-controls={currentRepair ? 'confirm-draft-repair' : undefined}
          onClick={() => setRepairChoice({ source: ast, options, report: rep })}>
          <Bolt /> {copy('审阅自动修复', 'Review automatic repair')}
        </button>
        {currentRepair && <div id="confirm-draft-repair" role="group"
          aria-label={copy('确认修复草稿', 'Confirm draft repair')}
          onKeyDown={e => { if (e.key === 'Escape') { e.stopPropagation(); cancelRepair(); } }}>
          <p>{copy(
            '修复针对整份当前草稿，不限于某一项诊断。只应用引擎支持的低风险修复，不会改写原文件或导出。',
            'This may change eligible text anywhere in the current draft, not just one diagnostic. It applies only supported low-risk repairs, does not write to the source file, and does not export.',
          )}</p>
          <button ref={repairCancel} type="button" className="btn-secondary" onClick={cancelRepair}>{copy('取消修复', 'Cancel repair')}</button>{' '}
          <button type="button" className="btn-vermilion" disabled={busy || fixing} onClick={e => void autoFix(e.currentTarget)}>
            {copy('应用低风险修复', 'Apply low-risk repairs')}
          </button>
        </div>}
      </section>}

      {checks.map((c, i) => {
        const bad = isIssue(c.severity);
        const label = c.id in CHECK_LABEL ? t(CHECK_LABEL[c.id]) : c.label;
        return (
          <div className={`diag-card stagger-item ${bad ? '' : 'fixed'}`} key={c.id} style={stagger(Math.min(i, MAX_STAGGER) + 1, { marginBottom: 10 })}>
            <div className="diag-laser" />
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 13.5, fontWeight: 700, color: TONE[c.severity] }}>
                {bad ? <AlertTriangle size={15} /> : <Check size={15} />}
                {label}
              </div>
              <span className="mono" style={{ fontSize: 11, color: 'var(--slate-light)' }}>{c.id}</span>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12, marginTop: 10, alignItems: 'center' }}>
              <div className="mono" style={{ fontSize: 11.5, background: 'rgba(17,17,19,0.04)', padding: '8px 10px', borderRadius: 7, overflowWrap: 'anywhere' }}>{c.detail}</div>
              <div className="mono" style={{ fontSize: 11.5, background: bad ? 'var(--amber-soft)' : 'var(--emerald-soft)', padding: '8px 10px', borderRadius: 7, color: bad ? '#93370D' : '#067647' }}>
                {c.fix ?? t('pre_no_action')}
              </div>
            </div>
            {ast && rep && c.id === 'encoding.replacement' && c.severity === 'error' && <div style={{ marginTop: 8 }}>
              <button type="button" aria-expanded={!!currentLocations} className="btn-secondary" onClick={() => {
                setLocationScan(currentLocations ? null : { source: ast, report: rep, result: findReplacementLocations(ast) });
              }}>{copy('查看替换字符位置', 'Inspect replacement character locations')}</button>
              {currentLocations?.limited && <p role="status">{copy('超出定位扫描上限，未显示部分结果。', 'Draft exceeds the location scan limit. No partial results shown.')}</p>}
              {currentLocations && !currentLocations.limited && <>
                <p role="status">{copy(
                  `当前草稿有 ${currentLocations.total} 处 U+FFFD，显示 ${currentLocations.locations.length} 处。未修改文本。`,
                  `${currentLocations.total} U+FFFD characters in this draft; showing ${currentLocations.locations.length}. No text changed.`,
                )}</p>
                <ol style={{ maxHeight: 220, overflow: 'auto', paddingInlineStart: 22 }}>
                  {currentLocations.locations.map(hit => <li key={`${hit.chapter}:${hit.block}:${hit.position}`} style={{ overflowWrap: 'anywhere' }}>
                    <small>{copy(`第 ${hit.chapter} 章 · 第 ${hit.block} 块 · 第 ${hit.position} 字符`,
                      `Chapter ${hit.chapter} · Block ${hit.block} · Character ${hit.position}`)}: {hit.title} ({hit.id})</small>
                    <div style={{ whiteSpace: 'pre-wrap' }}>{hit.before}<mark>{'\uFFFD'}</mark>{hit.after}</div>
                  </li>)}
                </ol>
              </>}
            </div>}

          </div>
        );
      })}

      <ReaderCompatibility />
      <details className="glass-card" style={{ padding: 14, marginTop: 16 }}>
        <summary>{lang === 'en' ? 'Review internal quality evidence' : '查看内部质量证据'}</summary>
        <QualityDossierPanel locale={lang} evaluate={api.internalQualityReview} />
      </details>
      <NativeWholeBookHelp lang={lang} />
      <ExportHistory key={historyDir} outDir={historyDir} busy={busy} />

      {ast && (
        <>
          <div className="stagger-item" style={stagger(9, { display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 14, marginTop: 14 })}>
            <div className="glass-card" style={{ padding: 15 }}>
              <div style={{ fontSize: 13, fontWeight: 700, marginBottom: 8 }}>{t('pre_meta_preview')}</div>
              <div style={{ fontSize: 12, lineHeight: 1.85, color: 'var(--slate)' }}>
                <div>{t('pre_f_title')}<strong style={{ color: 'var(--obsidian)' }}>{ast.title}</strong></div>
                <div>{t('pre_f_creator')}<strong style={{ color: 'var(--obsidian)' }}>{ast.author ?? t('pre_unfilled')}</strong></div>
                <div>{t('pre_f_publisher')}<strong>{ast.publisher ?? t('pre_unfilled')}</strong></div>
                <div>{t('pre_f_isbn')}<span className="mono">{ast.isbn ?? t('pre_unfilled')}</span></div>
                <div>{t('pre_f_language')}<span className="mono">{ast.language ?? 'zh-CN'}</span></div>
                <div>{t('pre_f_series')}<span className="mono">{ast.series_name ? `${ast.series_name} #${ast.series_index ?? '?'}` : '—'}</span></div>
                <div>{t('pre_f_date')}<span className="mono">{ast.publish_date ?? '—'}</span></div>
              </div>
            </div>
            <div className="glass-card" style={{ padding: 15 }}>
              <div style={{ fontSize: 13, fontWeight: 700, marginBottom: 8 }}>{t('pre_guarantees')}</div>
              <div style={{ fontSize: 12, lineHeight: 1.95, color: 'var(--slate)' }}>
                <div><Check size={12} style={{ color: 'var(--emerald)' }} /> {t('pre_g_css')}</div>
                <div><Check size={12} style={{ color: 'var(--emerald)' }} /> {t('pre_g_epub')}</div>
                <div><Check size={12} style={{ color: 'var(--emerald)' }} /> {t('pre_g_firewall')}{options.colophon ? t('pre_g_colophon') : ''}</div>
                <div><Check size={12} style={{ color: 'var(--emerald)' }} /> {t('pre_g_cache')}</div>
              </div>
            </div>
          </div>

          <div className="glass-card stagger-item" style={stagger(10, { marginTop: 16, padding: '14px 18px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 12 })}>
            <div className="mono" style={{ fontSize: 12, color: exportReady ? '#067647' : '#B54708' }}>
              {t(exportReady ? 'pre_gate_green' : 'pre_gate_red')}
              {currentExportReport ? ` · ${currentExportReport.elapsed_ms}ms · cache=${currentExportReport.cache_hit ? 'hit' : 'miss'}` : ''}
            </div>
            <section aria-label={copy('本地导出范围', 'Local export scope')}>
              <p>{t('pre_target', { formats: requestedFormats })}</p>
              <p>{copy('请求的渠道预设：', 'Requested channel preset: ')} <code>{options.channel || copy('默认', 'Default')}</code></p>
              <p>{copy('渠道预设仅用于本地导出设置。此流程不签名、不上传，也不代表渠道审核通过。',
                'The channel preset configures local export only. It does not sign or upload the files, or establish channel approval.')}</p>
              {!supportedFormats && <p role="status">{t('pre_local_formats_hold')}</p>}
            </section>
            <LocalPublicationWorkflow />
            {isTauri() && options.formats.includes('epub') && ast?.studio_volumes?.some(volume => volume.chapter_ids.length > 0) && <div style={{ margin: '8px 0 12px' }}>
              <label>
                <input type="checkbox" checked={options.epub_volume_toc ?? false} disabled={busy}
                  onChange={e => setOptions({ epub_volume_toc: e.target.checked })} />{' '}
                {lang === 'en' ? 'Include volume headings in the EPUB table of contents' : '在 EPUB 目录中显示卷标题'}
              </label>
              <p className="panel-subtitle">{lang === 'en'
                ? 'Reading order stays the same. Noncontiguous volumes appear again as continuations.'
                : '正文顺序不变；不连续的同卷章节会在原位置标为续卷。'}</p>
            </div>}
            {isTauri() && options.formats.includes('pdf') && <div style={{ margin: '8px 0 12px' }}>
              <label>
                <input type="checkbox" checked={options.pdf_book_endnotes ?? false}
                  disabled={busy || (!rep?.pdf_typst_on_path && !options.pdf_book_endnotes)}
                  onChange={e => setOptions({ pdf_book_endnotes: e.target.checked })} />{' '}
                {lang === 'en' ? 'Move PDF notes to the end of the book' : '在 PDF 末尾集中显示全书尾注'}
              </label>
              <p className="panel-subtitle">{rep?.pdf_typst_on_path
                ? (lang === 'en' ? 'Typst was found on PATH. Export will not fall back to a different renderer.' : '已在 PATH 找到 Typst。此选项不会回退到其他渲染方式。')
                : (lang === 'en' ? 'Book endnotes require local Typst on PATH. Ordinary PDF export is unchanged.' : '全书尾注需要 PATH 上的本地 Typst。普通 PDF 导出不受影响。')}</p>
            </div>}
            <button className="btn-vermilion" disabled={busy || !isTauri() || fixing || !exportReady} onClick={() => void buildCheckedDraft(t('pre_sign_title'))}>
              <ShieldCheck /> {t('pre_sign')}
            </button>
          </div>
          {isTauri() && received && <section className="glass-card" style={{ marginTop: 12, padding: 12, overflowWrap: 'anywhere' }}
            aria-label={copy('当前本地导出回执', 'Current local export receipt')}>
            <p>{copy('仅显示本次导出器返回的文件路径，未独立核验文件。',
              'File paths reported by the exporter for this exact draft and settings. Files were not independently verified.')}</p>
            <ul>{received.map(item => <li key={item.label}>{item.path
              ? <>{item.label}: <code>{item.path}</code></>
              : copy(`未报告输出：${item.label}`, `No output reported: ${item.label}`)}</li>)}</ul>
          </section>}
          {isTauri() && options.studio_sample && currentExportReport?.trial_copy_id != null &&
            <TrialEpubHandoff key={currentExportReport.trial_copy_id}
              copyId={currentExportReport.trial_copy_id} busy={busy} lang={lang} />}
        </>
      )}
    </>
  );
}

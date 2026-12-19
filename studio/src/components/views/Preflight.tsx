// 模块 5：印前预检中心。上下文 = 得分卡 + 分类审计；画布 = 真实体检诊断 + 一键修复 + 签发。
import { useEffect, useState } from 'react';
import { useStudio } from '../../state/store';
import { api } from '../../ipc';
import { downloadText } from '../../download';
import { anchorOf, replayClass, shootSightline } from '../fx';
import { AlertTriangle, Bolt, Check, ShieldCheck } from '../icons';
import { stagger } from '../stagger';
import type { I18nKey } from '../../i18n';
import type { Severity } from '../../types';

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
  const { t, ast, options, pfReport, setPfReport, runPreflight, toast, build, setAst, busy, report } = useStudio();
  const [filter, setFilter] = useState<'all' | 'issues'>('all');
  const [fixing, setFixing] = useState(false);

  // 进入视图或 AST / 选项变化时重跑体检（报告与导航徽标共用）。
  useEffect(() => {
    void runPreflight();
  }, [runPreflight]);

  async function autoFix(btn: HTMLElement) {
    if (!ast || fixing) return;
    setFixing(true);
    replayClass(btn.closest('.diag-card'), 'scanning');
    shootSightline(anchorOf(btn), document.getElementById('pf-score-num'));
    try {
      const res = await api.preflightAutoFix(ast, options);
      setAst(res.ast);
      setPfReport(res.report);
      toast(t(res.applied > 0 ? 'toast_pf_fixed' : 'toast_pf_nothing', { n: res.applied }), '#12B76A');
    } catch (e) {
      toast(t('toast_fix_fail', { msg: (e as Error).message }), '#F04438');
    } finally {
      setFixing(false);
    }
  }

  const rep = pfReport;
  const issueCount = rep ? rep.summary.errors + rep.summary.warns : 0;
  const checks = (rep?.checks ?? []).filter((c) => filter === 'all' || isIssue(c.severity));

  async function exportA11y() {
    if (!ast) return;
    try {
      const dto = await api.a11yReport(ast, options);
      downloadText(`${ast.title || 'book'}-a11y.md`, dto.markdown, 'text/markdown;charset=utf-8');
      toast(t('toast_a11y_done', { passed: dto.report.passed, warn: dto.report.warnings, fail: dto.report.failures }), dto.report.compliant ? '#12B76A' : '#F04438');
    } catch (e) {
      toast(t('toast_export_fail', { msg: (e as Error).message }), '#F04438');
    }
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 14, gap: 10, flexWrap: 'wrap' })}>
        <div style={{ fontSize: 19, fontWeight: 700 }}>{t('pre_diag')}</div>
        <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
          <button className={`tag-pill ${filter === 'all' ? 'active' : ''}`} onClick={() => setFilter('all')}>{t('pre_filter_all', { n: rep?.checks.length ?? 0 })}</button>
          <button className={`tag-pill ${filter === 'issues' ? 'active' : ''}`} onClick={() => setFilter('issues')}>{t('pre_filter_issues', { n: issueCount })}</button>
          <button className="btn-secondary" style={{ padding: '5px 12px', fontSize: 11.5, marginLeft: 4 }} disabled={!ast} onClick={() => void exportA11y()}>
            {t('pre_a11y')}
          </button>
        </div>
      </div>

      {!ast && (
        <div className="glass-card stagger-item" style={stagger(1, { padding: 20, fontSize: 12.5, color: 'var(--slate)' })}>{t('pre_import_first')}</div>
      )}

      {ast && checks.length === 0 && (
        <div className="glass-card stagger-item" style={stagger(1, { padding: 26, textAlign: 'center', color: 'var(--emerald)', fontWeight: 700 })}>
          {t('pre_ready')}
        </div>
      )}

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
            {bad && c.fix && (
              <div style={{ textAlign: 'right', marginTop: 10 }}>
                <button className="btn-vermilion" style={{ padding: '7px 14px', fontSize: 12 }} disabled={fixing || busy} onClick={(e) => void autoFix(e.currentTarget)}>
                  <Bolt /> {t('pre_autofix')}
                </button>
              </div>
            )}
          </div>
        );
      })}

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
            <div className="mono" style={{ fontSize: 12, color: rep?.ready ? '#067647' : '#B54708' }}>
              {t(rep?.ready ? 'pre_gate_green' : 'pre_gate_red')} • {t('pre_target')}
              {report ? ` • ${report.elapsed_ms}ms • cache=${report.cache_hit ? 'hit' : 'miss'}` : ''}
            </div>
            <button className="btn-vermilion" disabled={busy || !rep?.ready} onClick={() => void build(t('pre_sign_title'))}>
              <ShieldCheck /> {t('pre_sign')}
            </button>
          </div>
        </>
      )}
    </>
  );
}

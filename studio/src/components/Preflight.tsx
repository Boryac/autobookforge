import { useLayoutEffect, useRef, useState } from 'react';
import { api } from '../ipc';
import { preflightFix, studioEpubOptions } from '../core/preflight';
import { useStudio } from '../state/store';
import type { BookAst, BuildOptions, PreflightReport } from '../types';

const SEV_LABEL: Record<string, string> = { error: '阻断', warn: '警告', info: '提示', ok: '通过' };

interface SavedReport {
  report: PreflightReport;
  ast: BookAst;
  options: BuildOptions;
  current: () => boolean;
}

export function PreflightPanel() {
  const { ast, options, busy, setBusy, setError, captureStudioBuild } = useStudio();
  const [saved, setSaved] = useState<SavedReport | null>(null);
  const [discarded, setDiscarded] = useState(false);
  const latest = useRef({ ast, options });
  const mounted = useRef(true);
  const request = useRef(0);

  useLayoutEffect(() => {
    latest.current = { ast, options };
  }, [ast, options]);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  async function run() {
    if (!ast || busy || request.current !== 0) return;
    const checkedAst = ast;
    const checkedOptions = options;
    const revisionCurrent = captureStudioBuild();
    const requestId = ++request.current;
    setSaved(null);
    setDiscarded(false);
    setBusy(true);
    setError(null);
    const acceptCurrent = () => {
      if (!mounted.current || request.current !== requestId) return false;
      const current = latest.current;
      if (!revisionCurrent() || current.ast !== checkedAst || current.options !== checkedOptions) {
        setDiscarded(true);
        return false;
      }
      return true;
    };
    try {
      const report = await api.preflight(checkedAst, studioEpubOptions(checkedOptions));
      if (!acceptCurrent()) return;
      setSaved({ report, ast: checkedAst, options: checkedOptions, current: revisionCurrent });
    } catch (e) {
      if (!acceptCurrent()) return;
      const reason = typeof e === 'string' ? e : e instanceof Error ? e.message : '';
      setError(`体检失败：${reason.trim() || '请检查当前书稿和导出选项后重试。'}`, revisionCurrent);
    } finally {
      if (request.current === requestId) {
        request.current = 0;
        setBusy(false);
      }
    }
  }

  const report = saved && saved.ast === ast && saved.options === options && saved.current() ? saved.report : null;
  const stale = !report && (saved !== null || discarded);

  return (
    <div className="abf-preflight">
      <div className="abf-preflight-head">
        <button className="abf-btn primary" onClick={run} disabled={busy || !ast}>
          {busy ? '检查中…' : '运行出版前体检'}
        </button>
        <span
          role="status"
          aria-atomic="true"
          className={report ? `abf-badge ${report.ready ? 'success' : 'error'}` : stale ? 'abf-muted' : undefined}
        >
          {report ? (report.ready ? '体检通过' : '存在阻断项')
            : stale ? '当前书稿或导出选项已变更，请重新运行出版前体检。' : ''}
        </span>
      </div>

      {report && (
        <>
          <div className="abf-preflight-summary">
            <span className="s-error">{report.summary.errors} 阻断</span>
            <span className="s-warn">{report.summary.warns} 警告</span>
            <span className="s-ok">{report.summary.ok} 通过</span>
          </div>
          <ul className="abf-checks">
            {report.checks.map((c) => {
              const fix = preflightFix(c);
              return (
                <li key={c.id} className={`abf-check sev-${c.severity}`}>
                  <span className="abf-check-sev">{SEV_LABEL[c.severity]}</span>
                  <div className="abf-check-main">
                    <div className="abf-check-label">{c.label}</div>
                    <div className="abf-check-detail">{c.detail}</div>
                    {fix && <div className="abf-check-fix">建议：{fix}</div>}
                  </div>
                </li>
              );
            })}
          </ul>
        </>
      )}
      {!report && !stale && (
        <p className="abf-hint">对当前书稿执行结构 / 编码 / 排印 / 许可四类检查。</p>
      )}
    </div>
  );
}

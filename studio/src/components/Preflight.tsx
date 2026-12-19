import { useState } from 'react';
import { api } from '../ipc';
import { useStudio } from '../state/store';
import type { PreflightReport } from '../types';

const SEV_LABEL: Record<string, string> = { error: '阻断', warn: '警告', info: '提示', ok: '通过' };

export function PreflightPanel() {
  const { ast, setAst, options, busy, setBusy, setError } = useStudio();
  const [report, setReport] = useState<PreflightReport | null>(null);
  const [fixInfo, setFixInfo] = useState<string | null>(null);

  async function run() {
    if (!ast) return;
    setBusy(true);
    setError(null);
    try {
      setReport(await api.preflight(ast, options));
    } catch (e) {
      setError(`体检失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }

  async function autoFix() {
    if (!ast) return;
    setBusy(true);
    setError(null);
    try {
      const res = await api.preflightAutoFix(ast, options);
      setAst(res.ast);
      setReport(res.report);
      setFixInfo(
        res.applied > 0
          ? `已自动修复 ${res.applied} 项（低风险）${res.skipped > 0 ? `，跳过 ${res.skipped} 项` : ''}`
          : '没有可自动修复的项（仅支持低风险动作，如半角标点归一）。',
      );
    } catch (e) {
      setError(`自动修复失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="abf-preflight">
      <div className="abf-preflight-head">
        <button className="abf-btn primary" onClick={run} disabled={busy || !ast}>
          {busy ? '检查中…' : '运行出版前体检'}
        </button>
        <button className="abf-btn" onClick={autoFix} disabled={busy || !ast} title="执行 Fix Bus 中 risk=low 的修复（如半角标点归一），并复检">
          一键自动修复
        </button>
        {report && (
          <span className={`abf-badge ${report.ready ? 'success' : 'error'}`}>
            {report.ready ? '可发布' : '存在阻断项'}
          </span>
        )}
      </div>
      {fixInfo && <div className="abf-fix-info abf-muted">{fixInfo}</div>}

      {report && (
        <>
          <div className="abf-preflight-summary">
            <span className="s-error">{report.summary.errors} 阻断</span>
            <span className="s-warn">{report.summary.warns} 警告</span>
            <span className="s-ok">{report.summary.ok} 通过</span>
          </div>
          <ul className="abf-checks">
            {report.checks.map((c) => (
              <li key={c.id} className={`abf-check sev-${c.severity}`}>
                <span className="abf-check-sev">{SEV_LABEL[c.severity]}</span>
                <div className="abf-check-main">
                  <div className="abf-check-label">{c.label}</div>
                  <div className="abf-check-detail">{c.detail}</div>
                  {c.fix && <div className="abf-check-fix">建议：{c.fix}</div>}
                </div>
              </li>
            ))}
          </ul>
        </>
      )}
      {!report && <p className="abf-hint">对当前书稿执行结构 / 编码 / 排印 / 许可四类检查。</p>}
    </div>
  );
}

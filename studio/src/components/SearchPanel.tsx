import { useState } from 'react';
import { api } from '../ipc';
import { useStudio } from '../state/store';
import type { SearchReport } from '../types';

/** 全文检索替换：正则、范围限定、命中上下文预览、批量替换。 */
export function SearchPanel() {
  const { ast, setAst, busy, setBusy, setError } = useStudio();
  const [query, setQuery] = useState('');
  const [replacement, setReplacement] = useState('');
  const [regex, setRegex] = useState(false);
  const [caseInsensitive, setCaseInsensitive] = useState(false);
  const [scopeChapter, setScopeChapter] = useState<number | 'all'>('all');
  const [report, setReport] = useState<SearchReport | null>(null);

  function buildRequest(replace: boolean) {
    return {
      query,
      regex,
      case_insensitive: caseInsensitive,
      scope_chapter: scopeChapter === 'all' ? null : (scopeChapter as number),
      replacement,
      replace,
    };
  }

  async function preview() {
    if (!ast || !query) return;
    setBusy(true);
    setError(null);
    try {
      setReport(await api.searchReplace(ast, buildRequest(false)));
    } catch (e) {
      setError(`检索失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }

  async function replaceAll() {
    if (!ast || !query) return;
    setBusy(true);
    setError(null);
    try {
      const res = await api.searchReplace(ast, buildRequest(true));
      setReport(res);
      if (res.ast) setAst(res.ast);
    } catch (e) {
      setError(`替换失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }

  if (!ast) return null;

  return (
    <div className="abf-search">
      <div className="abf-search-form">
        <input
          className="abf-input"
          placeholder={regex ? '正则表达式，如 迫不(急)待' : '查找文本'}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <input
          className="abf-input"
          placeholder="替换为"
          value={replacement}
          onChange={(e) => setReplacement(e.target.value)}
        />
        <select value={scopeChapter} onChange={(e) => setScopeChapter(e.target.value === 'all' ? 'all' : Number(e.target.value))}>
          <option value="all">全书</option>
          {ast.chapters.map((c, i) => (
            <option key={c.id} value={i}>{c.title}</option>
          ))}
        </select>
        <div className="abf-search-opts">
          <label>
            <input type="checkbox" checked={regex} onChange={(e) => setRegex(e.target.checked)} /> 正则
          </label>
          <label>
            <input type="checkbox" checked={caseInsensitive} onChange={(e) => setCaseInsensitive(e.target.checked)} /> 忽略大小写
          </label>
        </div>
        <div className="abf-search-actions">
          <button className="abf-btn" onClick={preview} disabled={busy || !query}>
            查找预览
          </button>
          <button className="abf-btn primary" onClick={replaceAll} disabled={busy || !query}>
            全部替换
          </button>
        </div>
      </div>

      {report && (
        <>
          <div className="abf-search-summary abf-muted">
            {report.total} 处命中{report.truncated ? '（仅显示前 500）' : ''}
            {req_replace_report(report)}
          </div>
          <ul className="abf-search-matches">
            {report.matches.map((m, i) => (
              <li key={i} className={`abf-search-match kind-${m.block_kind}`}>
                <span className="abf-patch-loc">
                  {ast.chapters[m.chapter_index]?.title} · 块 {m.block_index + 1} ·{' '}
                  {m.block_kind === 'heading' ? '标题' : m.block_kind === 'quote' ? '引文' : '正文'}
                </span>
                <div className="abf-search-ctx">
                  …{m.before}
                  <mark>{m.text}</mark>
                  {m.after}…
                </div>
              </li>
            ))}
          </ul>
        </>
      )}
      {!report && (
        <p className="abf-hint">
          在原文层检索（可正则、可限定章节），命中带上下文预览；替换仅作用于命中文本，可先「查找预览」核对再「全部替换」。
        </p>
      )}
    </div>
  );
}

function req_replace_report(report: SearchReport): string {
  return report.replaced_blocks > 0 ? ` · 已替换 ${report.replaced_blocks} 个块` : '';
}

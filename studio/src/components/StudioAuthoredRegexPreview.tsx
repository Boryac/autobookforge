
import { StudioAuthoredRegexEditReview } from './StudioAuthoredRegexEditReview';
import { hashRegexEditBytes } from '../core/studioAuthoredRegexEdits';
import { useMemo, useRef, useState } from 'react';
import type { CleanerOriginal } from '../core/studioProductionCleaner';
import { buildAuthoredRegexCommand, hashAuthoredRegexRequest, prepareAuthoredRegexRequest,
  REGEX_LOCATOR_REPORT_MAX, verifyAuthoredRegexReport, type AuthoredRegexRequest } from '../core/studioAuthoredRegexPreview';

export function StudioAuthoredRegexPreview({ original }: { original: CleanerOriginal }) {
  const [open, setOpen] = useState(false), [pattern, setPattern] = useState('');
  const [allowed, setAllowed] = useState(''), [protectedRows, setProtectedRows] = useState('');
  const [prepared, setPrepared] = useState<{ request: AuthoredRegexRequest; sha: string; command: string } | null>(null);
  const [report, setReport] = useState<(NonNullable<ReturnType<typeof verifyAuthoredRegexReport>> & { sha: string }) | null>(null);
  const [status, setStatus] = useState('');
  const revision = useRef(0), reportRevision = useRef(0);
  const candidate = useMemo(() => prepareAuthoredRegexRequest(original, pattern, allowed, protectedRows),
    [original, pattern, allowed, protectedRows]);

  function invalidate() { revision.current++; reportRevision.current++; setPrepared(null); setReport(null); setStatus(''); }
  async function prepare() {
    invalidate();
    const token = revision.current;
    if (!candidate) return;
    try {
      const sha = await hashAuthoredRegexRequest(candidate.json);
      if (token !== revision.current) return;
      const command = buildAuthoredRegexCommand(original, sha);
      if (!command) { setStatus('原稿文件名不适用于本地命令。请使用便携文件名后重新选择原稿。'); return; }
      setPrepared({ request: candidate, sha, command });
    } catch { if (token === revision.current) setStatus('无法为精确请求计算摘要。'); }
  }
  function requestDownload() {
    if (!prepared) return;
    const anchor = document.createElement('a');
    let url: string | undefined;
    try {
      url = URL.createObjectURL(new Blob([prepared.request.json], { type: 'application/json;charset=utf-8' }));
      anchor.href = url; anchor.download = 'abf-regex-request.json'; document.body.append(anchor); anchor.click();
      setStatus('已请求保存精确 JSON，未运行匹配。');
    } catch { setStatus('请复制请求并按原样保存为 UTF-8，不要添加 BOM 或更改换行。'); }
    finally { anchor.remove(); if (url) { const value = url; setTimeout(() => URL.revokeObjectURL(value), 1000); } }
  }
  async function loadReport(file?: File) {
    const requestToken = revision.current, token = ++reportRevision.current;
    setReport(null); setStatus('');
    if (!file || !prepared) return;
    try {
      if (!file.name.toLowerCase().endsWith('.json') || !file.size || file.size > REGEX_LOCATOR_REPORT_MAX) throw new Error();
      const bytes = await file.arrayBuffer();
      if (requestToken !== revision.current || token !== reportRevision.current) return;
      const bound = verifyAuthoredRegexReport(original, prepared.request, prepared.sha, bytes);
      if (!bound) throw new Error();
      const sha = await hashRegexEditBytes(bytes);
      if (requestToken !== revision.current || token !== reportRevision.current) return;
      setReport({ ...bound, sha }); setStatus('定位报告与当前原稿和请求摘要一致；未应用任何改动。');
    } catch {
      if (requestToken === revision.current && token === reportRevision.current) setStatus('报告未通过核对。请检查匹配的请求、原稿摘要及定位范围。');
    }
  }

  return <section aria-label="作者正则只读预览">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) { invalidate(); setPattern(''); setAllowed(''); setProtectedRows(''); }
      setOpen(!open);
    }}>作者正则：只定位、不替换</button>
    {open && <>
      <p>只使用你亲自编写并确认的单行 Python 正则。原稿须为 128 KiB 内、LF 或 CRLF 的 UTF-8 TXT。Studio 不执行表达式或自动改文。</p>
      <label>作者正则 <input name="authored-regex-pattern" maxLength={400} value={pattern} onChange={event => {
        invalidate(); setPattern(event.currentTarget.value);
      }} /></label>
      <label>允许检查的物理行号（逗号或空格分隔，最多 32 行） <input name="authored-regex-allowed" maxLength={2048} value={allowed}
        onChange={event => { invalidate(); setAllowed(event.currentTarget.value); }} /></label>
      <label>额外保护的物理行号（可留空） <input name="authored-regex-protected" maxLength={2048} value={protectedRows}
        onChange={event => { invalidate(); setProtectedRows(event.currentTarget.value); }} /></label>
      <p>行号从 1 开始并包括空行。工具还会跳过首个非空行、标题、引文、链接和代码等受保护内容。</p>
      {candidate && <ol aria-label="待授权的原稿行" style={{ overflowWrap: 'anywhere' }}>
        {candidate.allowed_lines.map(line => <li key={line}>第 {line} 行：{[...candidate.rows[line - 1].slice(0, 160)].slice(0, 80).join('')}
          {candidate.protected_lines.includes(line) ? '（明确保护）' : ''}</li>)}
      </ol>}
      <button type="button" disabled={!candidate} onClick={() => void prepare()}>确认仅生成定位请求</button>
      {prepared && <>
        <p>请求 SHA-256：<code style={{ overflowWrap: 'anywhere' }}>{prepared.sha}</code></p>
        <label>请求 JSON <textarea name="authored-regex-request" value={prepared.request.json} readOnly rows={5}
          onFocus={event => event.currentTarget.select()} /></label>
        <button type="button" onClick={requestDownload}>下载精确请求 JSON</button>
        <p>将原稿和原样请求 JSON 放在项目根目录，手动运行。命令先核对两者摘要，只生成新的定位 JSON，不输出修改稿。</p>
        <label>PowerShell 定位命令 <textarea name="authored-regex-command" value={prepared.command} readOnly rows={5}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>核对实际定位报告 <input type="file" name="authored-regex-report" accept=".json,application/json" onChange={event => {
          void loadReport(event.currentTarget.files?.[0]); event.currentTarget.value = '';
        }} /></label>
      </>}
      {report && <>
        <p>已跳过：{report.skipped.length ? report.skipped.join('、') : '无'}。{report.truncated ? '报告截断，只显示前 64 个定位。' : ''}</p>
        <ol aria-label="已核对的只读定位" style={{ overflowWrap: 'anywhere' }}>
          {report.locators.map(locator => <li key={locator.line + ':' + locator.start}>
            第 {locator.line} 行，字符 [{locator.start}, {locator.end})：
            <span style={{ whiteSpace: 'pre-wrap' }}>{locator.before}<mark>{locator.excerpt}</mark>{locator.after}</span>
          </li>)}
        </ol>
        {!report.locators.length && <p>没有可显示的定位。</p>}
        {prepared && <StudioAuthoredRegexEditReview key={report.sha} original={original}
          requestSha={prepared.sha} locatorSha={report.sha} report={report} />}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

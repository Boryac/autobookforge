
import { useMemo, useRef, useState } from 'react';
import type { CleanerOriginal } from '../core/studioProductionCleaner';
import { buildRegexEditCommand, hashRegexEditBytes, prepareAuthoredRegexEdits, REGEX_EDIT_PROPOSAL_MAX, regexEditDecision,
  regexLocatorId, verifyRegexEditProposal, type RegexEditInput, type VerifiedLocatorReport,
  type AuthoredRegexEditSelection, type VerifiedRegexEditProposal } from '../core/studioAuthoredRegexEdits';

const blank: RegexEditInput = { operation: '', replacement: '' };
export function StudioAuthoredRegexEditReview({ original, requestSha, locatorSha, report }: {
  original: CleanerOriginal; requestSha: string; locatorSha: string; report: VerifiedLocatorReport;
}) {
  const [open, setOpen] = useState(false), [selection, setSelection] = useState<Record<string, RegexEditInput>>({});
  const [prepared, setPrepared] = useState<{ selection: AuthoredRegexEditSelection; sha: string; command: string } | null>(null);
  const [proposal, setProposal] = useState<VerifiedRegexEditProposal | null>(null);
  const [accepted, setAccepted] = useState(false), [status, setStatus] = useState('');
  const revision = useRef(0), proposalRevision = useRef(0);
  const plan = useMemo(() => prepareAuthoredRegexEdits(original, requestSha, locatorSha, report, selection),
    [original, requestSha, locatorSha, report, selection]);
  const apply = accepted && proposal && prepared ? buildRegexEditCommand(original, prepared.selection.pins, prepared.sha, proposal) : null;

  function invalidate() {
    revision.current++; proposalRevision.current++; setPrepared(null); setProposal(null); setAccepted(false); setStatus('');
  }
  function update(id: string, entry: RegexEditInput | null) {
    invalidate();
    setSelection(previous => {
      const next = { ...previous };
      if (entry) next[id] = entry;
      else delete next[id];
      return next;
    });
  }
  async function prepare() {
    invalidate();
    const token = revision.current;
    if (!plan) return;
    try {
      const sha = await hashRegexEditBytes(new TextEncoder().encode(plan.raw).buffer);
      if (token !== revision.current) return;
      const command = buildRegexEditCommand(original, plan.pins, sha);
      if (!command) throw new Error();
      setPrepared({ selection: plan, sha, command });
    } catch { if (token === revision.current) setStatus('无法验证选中改动的摘要或文件名。'); }
  }
  function saveJson(value: string, name: string) {
    const link = document.createElement('a');
    let url: string | undefined;
    try {
      url = URL.createObjectURL(new Blob([value], { type: 'application/json;charset=utf-8' }));
      link.href = url; link.download = name; document.body.append(link); link.click();
      setStatus('已请求保存原样 JSON，未运行命令或写入修改稿。');
    } catch { setStatus('可复制 JSON，并以原样 UTF-8 无 BOM、LF 保存。'); }
    finally { link.remove(); if (url) { const target = url; setTimeout(() => URL.revokeObjectURL(target), 1000); } }
  }
  async function importProposal(file?: File) {
    const requestToken = revision.current, token = ++proposalRevision.current;
    setProposal(null); setAccepted(false); setStatus('');
    const current = () => revision.current === requestToken && proposalRevision.current === token;
    if (!file || !prepared) return;
    try {
      if (!file.name.toLowerCase().endsWith('.json') || !file.size || file.size > REGEX_EDIT_PROPOSAL_MAX) throw new Error();
      const raw = await file.arrayBuffer();
      if (!current()) return;
      const result = await verifyRegexEditProposal(prepared.selection, prepared.sha, raw);
      if (!current()) return;
      if (!result) throw new Error();
      setProposal(result); setStatus('提案已与原稿、请求、定位、选段及候选摘要独立核对，尚未接受。');
    } catch { if (current()) setStatus('提案与当前审阅不符，未提供接受命令。'); }
  }
  if (report.truncated || !report.locators.length) return <p>报告已截断或没有匹配，不能发起修改提案。</p>;
  return <section aria-label="作者正则选段修改审阅">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) { invalidate(); setSelection({}); }
      setOpen(!open);
    }}>审阅明确选中的匹配修改</button>
    {open && <>
      <p>最多选择 8 个定位，再明确选择删除或填写字面替换。不会展开 $1、反向引用或表达式，也不会修改原稿。</p>
      <ol>{report.locators.map(item => {
        const id = regexLocatorId(item.line, item.start, item.end), entry = selection[id];
        return <li key={id}>
          <label><input type="checkbox" name={'regex-edit-pick-' + id} checked={!!entry}
            disabled={!entry && Object.keys(selection).length >= 8}
            onChange={event => update(id, event.currentTarget.checked ? blank : null)} />第 {item.line} 行 [{item.start}, {item.end})</label>
          <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{item.excerpt}</pre>
          {entry && <>
            <label>操作 <select name={'regex-edit-operation-' + id} value={entry.operation} onChange={event => {
              const value = event.currentTarget.value;
              if (value === '' || value === 'replace' || value === 'delete') update(id, { operation: value, replacement: '' });
            }}><option value="">请选择</option><option value="replace">字面替换</option><option value="delete">明确删除此匹配</option></select></label>
            {entry.operation === 'replace' && <label>替换文字 <input name={'regex-edit-replacement-' + id}
              maxLength={512} value={entry.replacement} onChange={event => update(id, { ...entry, replacement: event.currentTarget.value })} /></label>}
            {entry.operation && <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 12rem), 1fr))', gap: '1rem' }}>
              <div>原文<pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{item.excerpt}</pre></div>
              <div>修改后<pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
                {entry.operation === 'delete' ? '（删除）' : entry.replacement}</pre></div>
            </div>}
          </>}
        </li>;
      })}</ol>
      <button type="button" disabled={!plan} onClick={() => void prepare()}>确认选段并准备提案</button>
      {prepared && <>
        <p>在项目根目录以这些原名保存原稿、请求、定位报告和选段 JSON。手动命令会先核对四个摘要，只写新的提案 JSON。</p>
        <label>选段 JSON <textarea name="regex-edit-selection" readOnly rows={5} value={prepared.selection.raw}
          onFocus={event => event.currentTarget.select()} /></label>
        <button type="button" onClick={() => saveJson(prepared.selection.raw, 'abf-regex-selection.json')}>下载精确选段 JSON</button>
        <label>生成提案命令 <textarea name="regex-edit-propose-command" readOnly rows={4} value={prepared.command}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>独立核对实际提案 JSON <input type="file" name="regex-edit-proposal-file" accept=".json,application/json" onChange={event => {
          void importProposal(event.currentTarget.files?.[0]); event.currentTarget.value = '';
        }} /></label>
      </>}
      {proposal && prepared && <>
        <details><summary>核对完整候选文本</summary><textarea name="regex-edit-candidate-text" readOnly rows={8}
          value={prepared.selection.candidate} /></details>
        <p>候选 SHA-256：<code style={{ overflowWrap: 'anywhere' }}>{proposal.outputSha}</code></p>
        <label><input name="regex-edit-approval" type="checkbox" checked={accepted}
          onChange={event => setAccepted(event.currentTarget.checked)} /> 我接受这份精确提案，只生成独立的新 TXT。</label>
      </>}
      {apply && proposal && <>
        <label>决定 JSON <textarea name="regex-edit-decision" readOnly rows={4} value={regexEditDecision(proposal)}
          onFocus={event => event.currentTarget.select()} /></label>
        <button type="button" onClick={() => saveJson(regexEditDecision(proposal), 'abf-regex-decision.json')}>下载精确决定 JSON</button>
        <label>生成新 TXT 命令 <textarea name="regex-edit-apply-command" readOnly rows={4} value={apply}
          onFocus={event => event.currentTarget.select()} /></label>
        <p>手动运行后只生成新的 TXT；已存在文件不会覆盖。不会自动导入、排版或发布。</p>
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

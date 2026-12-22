import { useLayoutEffect, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import {
  buildStudioRuleProposalCommand, OFFLINE_RULE_REPORT_CAP, OFFLINE_RULE_SOURCE_CAP, readStudioOfflineRuleReview,
} from '../core/studioOfflineRuleReview';

type Verified = { current: () => boolean; sourceName: string; reportName: string;
  review: NonNullable<Awaited<ReturnType<typeof readStudioOfflineRuleReview>>> };

export function StudioOfflineRuleReview() {
  const { busy, captureStudioBuild } = useStudio();
  const [open, setOpen] = useState(false);
  const [source, setSource] = useState<File | null>(null);
  const [report, setReport] = useState<File | null>(null);
  const [verified, setVerified] = useState<Verified | null>(null);
  const [selected, setSelected] = useState<string[]>([]);
  const [shown, setShown] = useState(false);
  const [status, setStatus] = useState('');
  const generation = useRef(0), commandRef = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => () => { generation.current++; }, []);
  const active = verified?.current() ? verified : null;
  const review = active?.review;
  const command = active && shown ? buildStudioRuleProposalCommand(active.sourceName, active.reportName, active.review, selected) : null;

  function invalidate() {
    generation.current++; setVerified(null); setSelected([]); setShown(false); setStatus('');
  }

  async function verify() {
    if (busy || !source || !report) return;
    invalidate();
    const token = generation.current, sameDraft = captureStudioBuild();
    const current = () => generation.current === token && sameDraft();
    if (!source.name.toLowerCase().endsWith('.txt') || !report.name.toLowerCase().endsWith('.json') ||
        source.size > OFFLINE_RULE_SOURCE_CAP || report.size > OFFLINE_RULE_REPORT_CAP) {
      setStatus('请选原始 TXT（128 KiB 内）和原报告 JSON（256 KiB 内）。'); return;
    }
    try {
      const input = await source.arrayBuffer();
      if (!current() || input.byteLength > OFFLINE_RULE_SOURCE_CAP) return;
      const inspected = await report.arrayBuffer();
      if (!current()) return;
      const result = await readStudioOfflineRuleReview(input, inspected);
      if (!current()) return;
      if (!result) { setStatus('报告格式、原稿摘要或实际原文跨度不匹配。请重新运行 inspect 生成报告。'); return; }
      setVerified({ current, review: result, sourceName: source.name, reportName: report.name });
    } catch { if (current()) setStatus('无法读取所选本地文件。'); }
  }

  async function copy() {
    if (!command || !active?.current() || busy) return;
    try {
      await navigator.clipboard.writeText(command);
      if (active.current()) setStatus('已复制命令，未运行或修改原稿。');
    } catch {
      if (active.current()) {
        commandRef.current?.focus(); commandRef.current?.select();
        setStatus('已选中命令，请按 Ctrl+C 复制。');
      }
    }
  }

  const selectedParagraphs = new Set(review?.candidates.filter(row => selected.includes(row.id)).map(row => row.paragraph));
  return <section aria-label="离线规则精校审阅" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      invalidate(); setSource(null); setReport(null); setOpen(!open);
    }}>查看离线规则校对报告</button>
    {open && <>
      <p>选择 inspect 生成的原报告和原始 TXT。这里只核对本地文件并选择建议，不会应用修订。CLI 会重新比对规则库及完整报告字节。</p>
      <label>原始校对 TXT <input type="file" accept=".txt,text/plain" disabled={busy}
        onChange={event => { invalidate(); setSource(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <label>离线规则报告 JSON <input type="file" accept=".json,application/json" disabled={busy}
        onChange={event => { invalidate(); setReport(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <button type="button" disabled={busy || !source || !report} onClick={() => void verify()}>核对原稿与规则报告</button>
      {review && <>
        <details><summary>核对摘要</summary><p>已重新计算原稿 SHA-256：<code>{review.sourceSha}</code></p>
          <p>报告记录的规则库 SHA-256（未在 Studio 重新核对）：<code>{review.ruleSha}</code></p></details>
        <fieldset><legend>可选规则建议</legend>
          <p>规则置信分是启发式标记，不是准确率。选择 1–8 条精确建议，每个非空段落最多一条。</p>
          {review.ruleTruncated && <p role="status">候选报告已截断，仅可查看。用更小的原稿范围重跑 inspect 才能生成提案。</p>}
          {!!review.ruleWithheld && <p>报告有 {review.ruleWithheld} 条不适合精确替换的规则建议，未列入选择。</p>}
          {!review.candidates.length && <p>此报告没有可选规则建议。</p>}
          {review.candidates.map(row => {
            const checked = selected.includes(row.id);
            return <div key={row.id}>
              <label><input type="checkbox" checked={checked} disabled={busy || review.ruleTruncated ||
                (!checked && (selected.length >= 8 || selectedParagraphs.has(row.paragraph)))}
                onChange={() => {
                  if (!active?.current()) return;
                  setSelected(previous => checked ? previous.filter(id => id !== row.id) : [...previous, row.id]);
                  setShown(false); setStatus('');
                }} />
                {row.id} · 非空段 {row.paragraph} · {row.category} · {row.heuristic_confidence}
              </label>
              <p style={{ whiteSpace: 'pre-wrap' }}>原文：<del>{row.original}</del>　建议：<ins>{row.replacement}</ins></p>
              {row.note && <p>{row.note}</p>}
            </div>;
          })}
        </fieldset>
        <details><summary>成对标点 · 只读（{review.punctuation.findings.length} 条）</summary>
          {!review.punctuation.checked ? <p>本报告未完成成对标点审阅。</p> :
            <ol>{review.punctuation.findings.map(row => <li key={row.start}>
              Unicode 原稿位置 {row.start}：{row.code === 'unclosed_open' ? '未闭合的起始符' : '不匹配的闭合符'} {row.token}
              {row.expected && '（对应符号 ' + row.expected + '）'}
            </li>)}</ol>}
          {review.punctuation.truncated && <p>报告仅列出部分标点提示。</p>}
        </details>
        <details><summary>结构编号 · 只读（{review.numbering.findings.length} 条）</summary>
          {!review.numbering.checked ? <p>本报告未完成结构编号审阅。</p> :
            <ol>{review.numbering.findings.slice(0, 50).map((row, index) => <li key={index}>
              {row.code === 'duplicate_number' ? '编号重复' : '编号回退'} · 第 {row.earlier} 行「{row.earlierText}」及第 {row.current} 行「{row.currentText}」
            </li>)}</ol>}
          {review.numbering.findings.length > 50 && <p>这里只显示前 50 条，请查看原报告。</p>}
          {!!review.numbering.held && <p>{review.numbering.held} 个范围因编号证据不足未作判断。</p>}
        </details>
        <button type="button" disabled={busy || review.ruleTruncated || !selected.length}
          onClick={() => { if (active?.current()) { setShown(true); setStatus(''); } }}>预览所选提案命令</button>
        {shown && !command && <p>选择或文件名不支持生成 PowerShell 命令，请使用原工具手动填写。</p>}
        {command && <section aria-label="离线规则提案命令">
          <p>把这两份已核对文件放到项目根目录，手动在该目录运行。命令只生成新的 selected-rule-proposal.json，不会覆盖原稿或应用建议。</p>
          <label>PowerShell 提案命令 <textarea ref={commandRef} value={command} readOnly rows={3} spellCheck={false} /></label>
          <button type="button" disabled={busy} onClick={() => void copy()}>复制规则提案命令</button>
        </section>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

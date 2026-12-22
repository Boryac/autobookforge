
import { useMemo, useRef, useState } from 'react';
import type { ProductionCleanerOptions } from '../core/studioProductionCleaner';
import { buildProtectedHtmlApprovalHandoff, buildProtectedHtmlReviewCommand, buildRawHtmlProjectionCommand,
  HTML_CLEAN_LIMITS, readHtmlCleanerFile, verifyHtmlProjection, verifyProtectedHtmlReview,
  type HtmlCleanerFile, type HtmlCleanerSlot, type ProtectedHtmlReview } from '../core/studioProtectedHtmlCleaner';

const initial: ProductionCleanerOptions = { remove_ads: false, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false };
const flags: [keyof ProductionCleanerOptions, string][] = [
  ['remove_ads', '启用内置广告规则'], ['normalize_spaces', '规范空格'], ['smart_linebreak', '重排硬换行'], ['paragraph_indent', '插入首行缩进'],
];
const labels: Record<HtmlCleanerSlot, [string, string]> = {
  html: ['本地 HTML 原件', '.html,.htm,text/html'], txt: ['工具生成的原样投影 TXT', '.txt,text/plain'],
  sidecar: ['工具生成的保护行 JSON', '.json,application/json'], report: ['工具生成的实际清洗报告', '.json,application/json'],
  candidate: ['工具生成的未批准候选 TXT', '.txt,text/plain'],
};
const columnStyle = { display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 16rem), 1fr))', gap: '1rem' };
export function StudioProtectedHtmlCleaner() {
  const [open, setOpen] = useState(false), [options, setOptions] = useState(initial);
  const [files, setFiles] = useState<Partial<Record<HtmlCleanerSlot, HtmlCleanerFile>>>({});
  const [report, setReport] = useState<ProtectedHtmlReview | null>(null);
  const [accepted, setAccepted] = useState(false), [status, setStatus] = useState('');
  const validations = useRef(0), reads = useRef({ html: 0, txt: 0, sidecar: 0, report: 0, candidate: 0 });
  const { html, txt, sidecar } = files;
  const projection = useMemo(() => html && txt && sidecar ? verifyHtmlProjection(html, txt, sidecar) : null, [html, txt, sidecar]);
  const extract = html ? buildRawHtmlProjectionCommand(html) : null;
  const preview = projection ? buildProtectedHtmlReviewCommand(projection, options) : null;
  const accept = accepted && projection && report ? buildProtectedHtmlApprovalHandoff(projection, report) : null;

  function invalidate() { validations.current++; setReport(null); setAccepted(false); setStatus(''); }
  async function read(slot: HtmlCleanerSlot, file?: File) {
    const token = ++reads.current[slot];
    invalidate();
    setFiles(previous => ({ ...previous, [slot]: undefined }));
    if (!file) return;
    try {
      if (!file.size || file.size > HTML_CLEAN_LIMITS[slot]) throw new Error();
      const raw = await file.arrayBuffer();
      if (token !== reads.current[slot]) return;
      const result = await readHtmlCleanerFile(file.name, raw, slot);
      if (token !== reads.current[slot]) return;
      if (!result) throw new Error();
      setFiles(previous => ({ ...previous, [slot]: result }));
    } catch { if (token === reads.current[slot]) setStatus('文件后缀或大小不符合该步骤的要求。'); }
  }
  function picker(slot: HtmlCleanerSlot) {
    const [label, formats] = labels[slot];
    return <div>
      <label>{label} <input type="file" name={'html-cleaner-' + slot} accept={formats} onChange={event => {
        void read(slot, event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {files[slot] && <p style={{ overflowWrap: 'anywhere' }}>{files[slot]?.name}：{files[slot]?.sha}</p>}
    </div>;
  }
  async function verify() {
    invalidate();
    const token = validations.current;
    if (!projection || !files.report || !files.candidate) return;
    const result = await verifyProtectedHtmlReview(projection, files.report, files.candidate, options);
    if (token !== validations.current) return;
    setReport(result);
    setStatus(result ? '摘要、原文差异和全部受保护行的映射已核对；未批准或写入副本。' :
      '核对失败：源摘要、保护行、候选内容、差异范围或清洗选项不一致。');
  }
  return <section aria-label="保存网页的保护清洗审阅">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) {
        invalidate(); setFiles({});
        for (const slot of Object.keys(HTML_CLEAN_LIMITS) as HtmlCleanerSlot[]) reads.current[slot]++;
      }
      setOpen(!open);
    }}>保存的 HTML：保护代码行清洗</button>
    {open && <>
      <p>只选本地已保存的网页。Studio 不打开网页、不解析或显示原始 HTML，也不联网。命令由你在项目根目录手动运行。</p>
      {picker('html')}
      {extract && <label>生成投影与保护清单 <textarea name="html-cleaner-extract-command" readOnly rows={3} value={extract}
        onFocus={event => event.currentTarget.select()} /></label>}
      {html && <>
        {picker('txt')}{picker('sidecar')}
        {txt && sidecar && !projection && <p>投影字节、原始 HTML 摘要或保护行不符，或无保护行。无保护行的普通 TXT 可改用常规清洗。</p>}
      </>}
      {projection && <>
        <p>已匹配 {projection.protectedRows.length} 个保护行。此处不重新解析网页；原生工具会重做投影检查。</p>
        <fieldset><legend>本地清洗选项</legend>{flags.map(([key, label]) => <label key={key}><input type="checkbox"
          checked={options[key]} name={'html-cleaner-option-' + key} onChange={event => {
            invalidate(); setOptions({ ...options, [key]: event.currentTarget.checked });
          }} />{label}</label>)}</fieldset>
        {preview && <label>生成未批准候选与审阅报告 <textarea name="html-cleaner-preview-command" readOnly rows={4} value={preview}
          onFocus={event => event.currentTarget.select()} /></label>}
        {picker('report')}{picker('candidate')}
        <button type="button" disabled={!files.report || !files.candidate} onClick={() => void verify()}>核对报告与候选</button>
      </>}
      {report && <>
        <StudioLiteralProtectionEvidence report={report} />
        {report.truncated ? <p>报告截断；已验证的片段及保护映射仅供查看，不能批准。</p> :
          <label><input type="checkbox" name="html-cleaner-accept" checked={accepted}
            onChange={event => setAccepted(event.currentTarget.checked)} /> 我已核对实际完整候选，只接受为一个从未写入的独立新 TXT。</label>}
      </>}
      {accept && <>
        <label>决定 JSON <textarea name="html-cleaner-decision" readOnly rows={4} value={accept.decision}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>手动生成独立副本 <textarea name="html-cleaner-accept-command" readOnly rows={5} value={accept.command}
          onFocus={event => event.currentTarget.select()} /></label>
        <p>将决定原样保存为 abf-html-decision.json。命令会再次核对并只写新的 TXT，不覆盖原档、不自动导入或发布。</p>
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

export function StudioLiteralProtectionEvidence({ report }: { report: Pick<ProtectedHtmlReview,
  'count' | 'mapped' | 'lineEndingsChanged' | 'regionCount' | 'regions'> }) {
  return <>
        <p>{report.count} 个保护行与候选逐字一致，顺序及相邻关系已核对。普通换行仍可能变化。此证据只覆盖所选保护行。</p>
        {report.lineEndingsChanged && <p>原文与候选的换行有差异，请单独核对。</p>}
        <details><summary>保护行映射（最多前 10 行）</summary><ol>{report.mapped.map(row =>
          <li key={row.source}>原文第 {row.source} 行 → 候选第 {row.draft} 行
            <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{row.excerpt}</pre>
          </li>)}</ol></details>
        <details><summary>差异范围（{report.regionCount} 组，最多展示前 12 组短片段）</summary>
          <ol>{report.regions.map((item, index) => <li key={index}>
            原稿 [{item.sourceFirst}, {item.sourceStop}) → 候选 [{item.draftFirst}, {item.draftStop})
            <div style={columnStyle}><pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{item.before || '（无原文行）'}</pre>
              <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{item.after || '（无候选行）'}</pre></div>
          </li>)}</ol>
        </details>
  </>;
}

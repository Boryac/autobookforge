
import { useRef, useState } from 'react';
import { StudioApprovedCleanerEpub } from './StudioApprovedCleanerEpub';
import {
  buildCleanerApprovalHandoff, cleanerProductionPreviewCommand, CLEANER_DRAFT_MAX, CLEANER_REPORT_MAX, verifyProductionCleaner,
  type CleanerOriginal, type ProductionCleanerOptions,
} from '../core/studioProductionCleaner';

const initial: ProductionCleanerOptions = { remove_ads: false, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false };
const flags: [keyof ProductionCleanerOptions, string][] = [
  ['remove_ads', '启用 Python 内置广告与水印规则'],
  ['normalize_spaces', '规范空格'],
  ['smart_linebreak', '尝试重排硬换行'],
  ['paragraph_indent', '插入首行缩进'],
];
const columns = { display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 16rem), 1fr))', gap: '1rem' };
type Evidence = { name: string; bytes: ArrayBuffer };
type Decision = 'reviewed' | 'hold';

export function StudioProductionCleanerReview({ original }: { original: CleanerOriginal }) {
  const [open, setOpen] = useState(false);
  const [options, setOptions] = useState(initial);
  const [report, setReport] = useState<Evidence | null>(null), [draft, setDraft] = useState<Evidence | null>(null);
  const [verified, setVerified] = useState<Awaited<ReturnType<typeof verifyProductionCleaner>>>(null);
  const [status, setStatus] = useState('');
  const [marks, setMarks] = useState<Record<number, Decision>>({});
  const [accept, setAccept] = useState(false);
  const generation = useRef(0), fileTokens = useRef({ report: 0, draft: 0 });
  const sourceCommand = cleanerProductionPreviewCommand(original, options);
  const allReviewed = verified?.regions.every((_, index) => marks[index] === 'reviewed') ?? false;
  const approval = accept && allReviewed && verified && report ? buildCleanerApprovalHandoff(original, report.name, verified) : null;

  function reset() { setVerified(null); setMarks({}); setAccept(false); setStatus(''); }
  async function read(kind: 'report' | 'draft', file?: File) {
    generation.current++;
    const token = ++fileTokens.current[kind];
    reset();
    const set = kind === 'report' ? setReport : setDraft;
    set(null);
    if (!file) return;
    try {
      const cap = kind === 'report' ? CLEANER_REPORT_MAX : CLEANER_DRAFT_MAX;
      if (!file.name.toLowerCase().endsWith(kind === 'report' ? '.json' : '.txt') || !file.size || file.size > cap) throw new Error();
      const bytes = await file.arrayBuffer();
      if (token !== fileTokens.current[kind]) return;
      if (!bytes.byteLength || bytes.byteLength > cap) throw new Error();
      set({ name: file.name, bytes });
    } catch {
      if (token === fileTokens.current[kind]) setStatus('文件格式或大小不符。请选择原样 JSON 报告或原样候选 TXT。');
    }
  }
  async function check() {
    if (!report || !draft) return;
    const token = ++generation.current;
    reset();
    const result = await verifyProductionCleaner(original, report.bytes, draft.bytes);
    if (token !== generation.current) return;
    setVerified(result);
    setStatus(result ? '原稿、报告和实际候选字节已完成对应核对；尚未批准任何改动。' :
      '核对未通过：摘要、文件名或行号不符，或报告已截断。未提供接受命令。');
  }
  function mark(index: number, value: Decision) {
    setMarks(previous => ({ ...previous, [index]: value })); setAccept(false);
  }
  return <section aria-label="Python 生产清洗审阅">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) { generation.current++; fileTokens.current.report++; fileTokens.current.draft++; setReport(null); setDraft(null); reset(); }
      setOpen(!open);
    }}>审阅 Python 清洗候选</button>
    {open && <>
      <p>与上方本机规则副本独立。手动运行 Python 可写出新的报告和未批准候选，绝不覆盖源 TXT。Studio 不执行命令或上传文件。</p>
      <fieldset><legend>生产审阅选项</legend>{flags.map(([name, label]) =>
        <label key={name}><input type="checkbox" checked={options[name]} onChange={event => {
          setOptions({ ...options, [name]: event.currentTarget.checked });
        }} />{label}</label>)}</fieldset>
      {sourceCommand ? <label>生成独立候选的命令 <textarea name="production-cleaner-preview-command" rows={3} readOnly value={sourceCommand}
        onFocus={event => event.currentTarget.select()} /></label> :
        <p>原稿文件名不适用于此命令。请选择便携文件名的原稿。</p>}
      <p>在项目根目录运行，将原 TXT 与输出文件放在这里。已有同名输出会被拒绝；另选新名字，不要覆盖旧稿。</p>
      <label>原样报告 JSON <input name="production-cleaner-report-file" type="file" accept=".json,application/json" onChange={event => {
        void read('report', event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      <label>实际候选 TXT <input name="production-cleaner-draft-file" type="file" accept=".txt,text/plain" onChange={event => {
        void read('draft', event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      <button type="button" disabled={!report || !draft} onClick={() => void check()}>核验原稿、报告与候选</button>
      {verified && <>
        <p>报告选项：{flags.filter(([name]) => verified.options[name]).map(([, label]) => label).join('、') || '未开启额外清洗规则'}。</p>
        <p>这些仅是两份文本的对齐区间，不能判定是哪个规则导致变化。逐项核对记录不用于重组候选。</p>
        {verified.lineEndingsChanged && <p>原稿与候选的换行或 BOM 也有差别，可能不在逐行区间里；请同时核对完整文本。</p>}
        <details><summary>对照完整原稿与候选</summary><div style={columns}>
          <label>完整原稿 <textarea name="production-cleaner-full-original" readOnly rows={8} value={original.text} /></label>
          <label>完整候选 <textarea name="production-cleaner-full-draft" readOnly rows={8} value={verified.draft} /></label>
        </div></details>
        {verified.regions.length > 0 && <ol>{verified.regions.map((region, index) => <li key={index}><details>
          <summary>原稿 [{region.sourceFirst}, {region.sourceStop}) → 候选 [{region.draftFirst}, {region.draftStop})　
            {marks[index] === 'reviewed' ? '已核对' : marks[index] === 'hold' ? '暂不接受' : '待审阅'}</summary>
          <div style={columns}>
            <div>原稿区间<pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{region.before || '（空）'}</pre></div>
            <div>候选区间<pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{region.after || '（空）'}</pre></div>
          </div>
          <button type="button" onClick={() => mark(index, 'reviewed')}>标记此区间已核对</button>
          <button type="button" onClick={() => mark(index, 'hold')}>暂不接受此区间</button>
        </details></li>)}</ol>}
        <p>行号从 1 开始，右端不含。只要还有区间未核对或暂不接受，就不能接受整份候选。</p>
        <button type="button" onClick={() => { setMarks({}); setAccept(false); }}>撤销此审阅的全部决定</button>
        {allReviewed && original.text !== verified.draft &&
          <label><input type="checkbox" name="production-cleaner-accept" checked={accept} onChange={event => setAccept(event.currentTarget.checked)} />
            我核对了完整候选（包括换行），接受这份完整候选，不分段替换原稿。</label>}
        {approval && <>
          <label>决定 JSON <textarea name="production-cleaner-decision" rows={4} value={approval.decision} readOnly
            onFocus={event => event.currentTarget.select()} /></label>
          <label>生成新副本命令 <textarea name="production-cleaner-approve-command" rows={3} value={approval.command} readOnly
            onFocus={event => event.currentTarget.select()} /></label>
          <p>保存 UTF-8 决定 JSON 为 abf-cleaner-decision.json，保留原样报告及原稿。Python 会再独立核验并只写新的 TXT；不是发布批准。</p>
          {report && <StudioApprovedCleanerEpub key={verified.draftSha+':'+verified.reportSha+':'+report.name}
            pins={{sourceName:original.name,sourceSha:original.sha,reportName:report.name,reportSha:verified.reportSha,candidateSha:verified.draftSha}} />}
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

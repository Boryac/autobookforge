
import { useMemo, useRef, useState } from 'react';
import { StudioLiteralProtectionEvidence } from './StudioProtectedHtmlCleaner';
import { HTML_CLEAN_LIMITS, readHtmlCleanerFile, type HtmlCleanerFile } from '../core/studioProtectedHtmlCleaner';
import type { CleanerOriginal, ProductionCleanerOptions } from '../core/studioProductionCleaner';
import { AUTHOR_PROTECTED_KINDS, authorProtectedApproval, authorProtectedPreviewCommand, authorProtectedRows, prepareAuthorProtectedScope,
  sealAuthorProtectedScope, verifyAuthorProtectedReview, type AuthorProtectedKind, type AuthorProtectedRange,
  type AuthorProtectedScope, type AuthorProtectedReview } from '../core/studioAuthorProtectedTxt';

const initial: ProductionCleanerOptions = { remove_ads: false, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false };
const flags: [keyof ProductionCleanerOptions, string][] = [
  ['remove_ads', '内置广告筛查'], ['normalize_spaces', '空格规范化'], ['smart_linebreak', '重排硬换行'], ['paragraph_indent', '段首缩进'],
];
const kinds: Record<AuthorProtectedKind, string> = { poetry: '诗歌', dialogue: '对话', script: '脚本或台词', code: '代码',
  formula: '公式', verbatim: '原样保留', citation: '引用', copyright: '版权内容' };
type Intake = 'report' | 'candidate';

export function StudioAuthorProtectedTxt({ original }: { original: CleanerOriginal }) {
  const [open, setOpen] = useState(false), [ranges, setRanges] = useState<AuthorProtectedRange[]>([]);
  const [first, setFirst] = useState(''), [last, setLast] = useState(''), [kind, setKind] = useState<AuthorProtectedKind | ''>('');
  const [opts, setOpts] = useState(initial);
  const [sealed, setSealed] = useState<{ scope: AuthorProtectedScope; command: string } | null>(null);
  const [files, setFiles] = useState<Partial<Record<Intake, HtmlCleanerFile>>>({});
  const [verified, setVerified] = useState<AuthorProtectedReview | null>(null);
  const [accepted, setAccepted] = useState(false), [status, setStatus] = useState('');
  const tokens = useRef({ scope: 0, report: 0, candidate: 0, check: 0 });
  const rows = useMemo(() => authorProtectedRows(original), [original]);
  const approval = accepted && sealed && verified ? authorProtectedApproval(original, sealed.scope, verified) : null;
  function invalidate() {
    tokens.current.scope++; tokens.current.report++; tokens.current.candidate++; tokens.current.check++;
    setSealed(null); setFiles({}); setVerified(null); setAccepted(false); setStatus('');
  }
  function addRange() {
    if (!kind || !/^[1-9][0-9]{0,3}$/.test(first) || !/^[1-9][0-9]{0,3}$/.test(last)) return;
    const next = [...ranges, { start_row: Number(first), end_row: Number(last), kind }].sort((a,b) => a.start_row - b.start_row);
    if (!prepareAuthorProtectedScope(original, next)) {
      setStatus('请选择真实行号，禁止重叠，最多 256 段。长文需使用分章审阅。'); return;
    }
    invalidate(); setRanges(next); setFirst(''); setLast(''); setKind('');
  }
  async function prepare() {
    invalidate();
    const token = tokens.current.scope;
    try {
      const scope = await sealAuthorProtectedScope(original, ranges);
      if (token !== tokens.current.scope) return;
      const command = scope && authorProtectedPreviewCommand(original, scope, opts);
      if (!scope || !command) throw new Error();
      setSealed({ scope, command });
    } catch { if (token === tokens.current.scope) setStatus('无法固定原稿、行范围或命令文件名。'); }
  }
  function download(value: string, name: string) {
    const link = document.createElement('a');
    let url: string | undefined;
    try {
      url = URL.createObjectURL(new Blob([value], { type: 'application/json;charset=utf-8' }));
      link.href = url; link.download = name; document.body.append(link); link.click();
      setStatus('已请求保存原样 JSON，未执行命令或写入原稿。');
    } catch { setStatus('请复制 JSON，以 UTF-8、无 BOM、原换行保存。'); }
    finally { link.remove(); if (url) { const target = url; setTimeout(() => URL.revokeObjectURL(target), 1000); } }
  }
  async function load(which: Intake, file?: File) {
    const token = ++tokens.current[which];
    tokens.current.check++; setVerified(null); setAccepted(false); setStatus('');
    setFiles(previous => ({ ...previous, [which]: undefined }));
    if (!file) return;
    try {
      if (!file.size || file.size > HTML_CLEAN_LIMITS[which]) throw new Error();
      const raw = await file.arrayBuffer();
      if (token !== tokens.current[which]) return;
      const result = await readHtmlCleanerFile(file.name, raw, which);
      if (token !== tokens.current[which]) return;
      if (!result) throw new Error();
      setFiles(previous => ({ ...previous, [which]: result }));
    } catch { if (token === tokens.current[which]) setStatus('请选择正确后缀且未超过大小限制的原样报告或候选。'); }
  }
  async function check() {
    const token = ++tokens.current.check;
    setVerified(null); setAccepted(false); setStatus('');
    if (!sealed || !files.report || !files.candidate) return;
    const result = await verifyAuthorProtectedReview(original, sealed.scope, files.report, files.candidate, opts);
    if (token !== tokens.current.check) return;
    setVerified(result);
    setStatus(result ? '所有声明保护行及实际候选字节已核对，未批准或执行。' :
      '无法核对当前原稿、清单、保护映射、报告与候选。未提供接受命令。');
  }

  return <section aria-label="作者自选 TXT 保护行">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) { invalidate(); setRanges([]); setFirst(''); setLast(''); setKind(''); }
      setOpen(!open);
    }}>TXT 清洗：作者指定保护行</button>
    {open && <>
      <p>明确选择不应清洗的物理行，不会自动判断。行号从 1 开始，含空行。只使用当前已校验原稿；Studio 不执行任何命令。</p>
      {rows.length > 2400 && <p>当前文件超过 2,400 行，请改用长书分章审阅。</p>}
      <p>原稿物理行：{rows.length}。原稿摘要包含原始 BOM；原文投影只消费一个传输签名。</p>
      <label>保护起始行 <input name="author-protected-first" value={first} maxLength={5} onChange={event => setFirst(event.currentTarget.value)} /></label>
      <label>保护结束行（包含） <input name="author-protected-last" value={last} maxLength={5} onChange={event => setLast(event.currentTarget.value)} /></label>
      <label>保护类型 <select name="author-protected-kind" value={kind} onChange={event => {
        const value = event.currentTarget.value; setKind(AUTHOR_PROTECTED_KINDS.find(item => item === value) ?? '');
      }}><option value="">请选择</option>{AUTHOR_PROTECTED_KINDS.map(key => <option key={key} value={key}>{kinds[key]}</option>)}</select></label>
      <button type="button" disabled={!first || !last || !kind || rows.length > 2400 || ranges.length >= 256}
        onClick={addRange}>明确添加保护范围</button>
      <ol>{ranges.map(range => <li key={range.start_row}>第 {range.start_row}–{range.end_row} 行：{kinds[range.kind]}
        <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
          {[...rows[range.start_row - 1].slice(0, 240)].slice(0, 120).join('')}
        </pre>
        <button type="button" onClick={() => { invalidate(); setRanges(previous => previous.filter(item => item !== range)); }}>移除此范围</button>
      </li>)}</ol>
      <fieldset><legend>预览选项</legend>{flags.map(([flag, label]) => <label key={flag}><input type="checkbox" checked={opts[flag]}
        onChange={event => { invalidate(); setOpts({ ...opts, [flag]: event.currentTarget.checked }); }} />{label}</label>)}</fieldset>
      <button type="button" disabled={!ranges.length} onClick={() => void prepare()}>核对范围并准备只读审阅</button>
      {sealed && <>
        <label>保护范围 JSON <textarea name="author-protected-scope" value={sealed.scope.body} readOnly rows={4}
          onFocus={event => event.currentTarget.select()} /></label>
        <button type="button" onClick={() => download(sealed.scope.body, 'abf-author-protected-scope.json')}>下载精确保护清单</button>
        <label>PowerShell 预览命令 <textarea name="author-protected-preview-command" value={sealed.command} readOnly rows={4}
          onFocus={event => event.currentTarget.select()} /></label>
        <p>手动运行后，分别选入报告及未批准候选。不要改动生成的文件字节。</p>
        <label>实际报告 JSON <input name="author-protected-report" type="file" accept=".json,application/json"
          onChange={event => { void load('report', event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
        <label>实际候选 TXT <input name="author-protected-candidate" type="file" accept=".txt,text/plain"
          onChange={event => { void load('candidate', event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
        <button type="button" disabled={!files.report || !files.candidate} onClick={() => void check()}>核对保护行与实际候选</button>
      </>}
      {verified && <>
        <StudioLiteralProtectionEvidence report={verified} />
        {verified.preservedFeff && <p>候选保留作者的起始 U+FEFF，并包含单独的 UTF-8 传输签名。</p>}
        {verified.truncated ? <p>报告截断：只能查看现有证据，不能接受。</p> :
          <label><input name="author-protected-accept" type="checkbox" checked={accepted}
            onChange={event => setAccepted(event.currentTarget.checked)} />我已核对完整候选，只接受为独立的新 TXT。</label>}
      </>}
      {approval && <>
        <label>接受决定 JSON <textarea name="author-protected-decision" readOnly rows={4} value={approval.decision}
          onFocus={event => event.currentTarget.select()} /></label>
        <button type="button" onClick={() => download(approval.decision, 'abf-author-protected-decision.json')}>下载精确决定 JSON</button>
        <label>手动生成独立副本 <textarea name="author-protected-accept-command" readOnly rows={4} value={approval.command}
          onFocus={event => event.currentTarget.select()} /></label>
        <p>原样保存决定后手动执行。只写新文件，未修改、自动导入或发布原稿。</p>
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

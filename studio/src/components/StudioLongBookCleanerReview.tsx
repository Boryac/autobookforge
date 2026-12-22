
import { StudioLongBookPartialApproval } from './StudioLongBookPartialApproval';
import { useRef, useState } from 'react';
import type { ProductionCleanerOptions } from '../core/studioProductionCleaner';
import { buildLongBookReviewCommand, LONG_BOOK_LIMITS, readLongBookOriginal, readLongBookScope, verifyLongBookReview,
  type LongBookOriginal, type LongBookScope } from '../core/studioLongBookCleaner';

const initial: ProductionCleanerOptions = { remove_ads: false, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false };
const optionsList: [keyof ProductionCleanerOptions, string][] = [
  ['remove_ads', '启用内置广告规则'], ['normalize_spaces', '规范空格'], ['smart_linebreak', '重排硬换行'], ['paragraph_indent', '插入首行缩进'],
];
const reasons: Record<string, string> = {
  chapter_byte_budget: '超过 512 KiB', chapter_line_budget: '超过 2,400 物理行',
  empty_chapter_body: '正文为空', authored_protected_ranges_not_supported_by_cleaner: '有作者声明的正文保护范围',
  cleaner_comparison_budget_or_validation: '超出 Python 对比预算或未通过验证',
};

export function StudioLongBookCleanerReview() {
  const [open, setOpen] = useState(false);
  const [source, setSource] = useState<LongBookOriginal | null>(null);
  const [scope, setScope] = useState<LongBookScope | null>(null);
  const [selected, setSelected] = useState<number[]>([]);
  const [options, setOptions] = useState(initial);
  const [report, setReport] = useState<(NonNullable<Awaited<ReturnType<typeof verifyLongBookReview>>> & { name: string }) | null>(null);
  const [status, setStatus] = useState('');
  const sourceVersion = useRef(0), scopeVersion = useRef(0), reportVersion = useRef(0);
  const command = source && scope ? buildLongBookReviewCommand(source, scope, selected, options) : null;
  function clearReport() { reportVersion.current++; setReport(null); setStatus(''); }

  async function loadBook(file?: File) {
    const current = ++sourceVersion.current;
    scopeVersion.current++; clearReport();
    setSource(null); setScope(null); setSelected([]);
    if (!file) return;
    try {
      if (!file.size || file.size > LONG_BOOK_LIMITS.source) throw new Error();
      const raw = await file.arrayBuffer();
      if (current !== sourceVersion.current) return;
      const loaded = await readLongBookOriginal(file.name, raw);
      if (current !== sourceVersion.current) return;
      if (!loaded) throw new Error();
      setSource(loaded);
    } catch { if (current === sourceVersion.current) setStatus('请选择 8 MiB、80,000 行以内的 UTF-8 LF/CRLF 原稿。'); }
  }
  async function loadScope(file?: File) {
    const current = ++scopeVersion.current;
    clearReport(); setScope(null); setSelected([]);
    if (!file || !source) return;
    try {
      if (!file.size || file.size > LONG_BOOK_LIMITS.scope) throw new Error();
      const raw = await file.arrayBuffer();
      if (current !== scopeVersion.current) return;
      const loaded = await readLongBookScope(source, file.name, raw);
      if (current !== scopeVersion.current) return;
      if (!loaded) throw new Error();
      setScope(loaded);
    } catch { if (current === scopeVersion.current) setStatus('确认清单与原稿摘要、精确章名或行号不符。请先取得正确的作者确认清单。'); }
  }
  async function loadReport(file?: File) {
    clearReport();
    const current = reportVersion.current;
    if (!file || !source || !scope || !command) return;
    try {
      if (!file.name.toLowerCase().endsWith('.json') || !file.size || file.size > LONG_BOOK_LIMITS.report) throw new Error();
      const raw = await file.arrayBuffer();
      if (current !== reportVersion.current) return;
      const verified = await verifyLongBookReview(source, scope, selected, options, raw);
      if (current !== reportVersion.current) return;
      if (!verified) throw new Error();
      setReport({ ...verified, name: file.name }); setStatus('已核对原稿、章界、选章及报告中的原文区间和摘要。未验证实际候选文件。');
    } catch { if (current === reportVersion.current) setStatus('报告未通过核对。请检查源文件、确认清单、选章和清洗选项。'); }
  }

  return <section aria-label="长书分章清洗审阅">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) {
        sourceVersion.current++; scopeVersion.current++; clearReport();
        setSource(null); setScope(null); setSelected([]);
      }
      setOpen(!open);
    }}>长书：仅审阅指定章节</button>
    {open && <>
      <p>独立选择最多 8 MiB 的原稿及作者确认的有序章名 JSON。每次最多选 8 章，只展示有界的原文片段和候选行号，不加载全文到界面。</p>
      <label>长书原稿 TXT <input name="long-cleaner-source" type="file" accept=".txt,text/plain" onChange={event => {
        void loadBook(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {source && <>
        <p style={{ overflowWrap: 'anywhere' }}>原稿 SHA-256：{source.sha}（{source.bytes.length} 字节）</p>
        <label>作者确认的章名与保护范围 JSON <input type="file" name="long-cleaner-scope" accept=".json,application/json" onChange={event => {
          void loadScope(event.currentTarget.files?.[0]); event.currentTarget.value = '';
        }} /></label>
      </>}
      {scope && <>
        <p style={{ overflowWrap: 'anywhere' }}>清单 SHA-256：{scope.sha}，包含 {scope.chapters.length} 个有序章名。</p>
        <fieldset><legend>选择章号（{selected.length}/8）</legend>{scope.chapters.map(({ line, heading }, index) =>
          <label key={line}><input type="checkbox" name={'long-cleaner-chapter-' + (index + 1)}
            checked={selected.includes(index + 1)} disabled={selected.length >= 8 && !selected.includes(index + 1)} onChange={event => {
              const checked = event.currentTarget.checked;
              setSelected(previous => checked ? [...previous, index + 1] : previous.filter(item => item !== index + 1));
              clearReport();
            }} /> 第 {index + 1} 章（第 {line} 行）：{heading}</label>)}</fieldset>
        <fieldset><legend>手动审阅选项</legend>{optionsList.map(([name, label]) => <label key={name}>
          <input type="checkbox" name={'long-cleaner-' + name} checked={options[name]} onChange={event => {
            setOptions({ ...options, [name]: event.currentTarget.checked }); clearReport();
          }} />{label}</label>)}</fieldset>
      </>}
      {scope && selected.length > 0 && !command && <p>此原稿或清单文件名不能用于命令，未提供命令。</p>}
      {command && <>
        <p>在已配置 AutoBookForge 的项目根目录手动运行。命令先核对两份输入摘要，只写出新的报告 JSON，不生成或拼接候选。</p>
        <label>PowerShell 分章审阅命令 <textarea name="long-cleaner-command" readOnly rows={5} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>核对实际分章报告 <input type="file" name="long-cleaner-report" accept=".json,application/json" onChange={event => {
          void loadReport(event.currentTarget.files?.[0]); event.currentTarget.value = '';
        }} /></label>
      </>}
      {report && <>
        <p style={{ overflowWrap: 'anywhere' }}>报告 SHA-256：{report.reportSha}</p>
        <p>以下仅为所选章节的审阅证据。此处尚未验证实际候选，不代表整书审阅、接受或出版许可。</p>
        <ol aria-label="已核对的所选章节">{report.entries.map(chapter => <li key={chapter.ordinal}><details>
          <summary>第 {chapter.ordinal} 章：{chapter.state === 'held' ? '暂缓' :
            chapter.state === 'review_incomplete' ? '报告截断' : '已核对审阅证据'}，原稿 [{chapter.spanStart}, {chapter.spanStop})</summary>
          <p style={{ overflowWrap: 'anywhere' }}>所选源片段 SHA-256：{chapter.sourceSha}</p>
          {chapter.earlyBoundary && <p>报告在下一确认章名之前截断本章。此处核对原字节边界，不独立判定卷首含义。</p>}
          {chapter.reason ? <p>{reasons[chapter.reason] ?? chapter.reason}，无候选供接受。</p> : <>
            <p style={{ overflowWrap: 'anywhere' }}>对齐报告 SHA-256：{chapter.fidelitySha}。报告声称的候选 SHA-256：{chapter.draftSha}。</p>
            <p>共有 {chapter.changedCount} 组变化，报告提供 {chapter.locatorCount} 组；这里最多显示 12 组短片段。</p>
            <ol>{chapter.locators?.map((item, index) => <li key={index}>
              原稿 [{item.first}, {item.stop}) → 候选章内 [{item.draftFirst}, {item.draftStop})
              <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{item.excerpt || '（原稿空区间）'}</pre>
            </li>)}</ol>
          </>}
        </details></li>)}</ol>
        {source && scope && <StudioLongBookPartialApproval key={report.reportSha} source={source} scope={scope} report={report} />}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

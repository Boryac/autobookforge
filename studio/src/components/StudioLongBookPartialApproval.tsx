
import { useMemo, useRef, useState } from 'react';
import type { LongBookOriginal, LongBookScope } from '../core/studioLongBookCleaner';
import { buildChapterCandidateCommand, buildPartialChapterApprovalCommand, CHAPTER_CANDIDATE_MAX, CHAPTER_PAGE, CHAPTER_RECEIPT_MAX,
  chapterApprovalDecision, chapterPage, hashChapterPreview, reviewedChapter, verifyChapterCandidate, verifyChapterPreviewReceipt,
  type ChapterPreviewReceipt, type SelectedChapterReview, type VerifiedChapterCandidate } from '../core/studioLongBookPartialApproval';

const grid = { display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 16rem), 1fr))', gap: '1rem' };
export function StudioLongBookPartialApproval({ source, scope, report }: {
  source: LongBookOriginal; scope: LongBookScope; report: SelectedChapterReview;
}) {
  const [open, setOpen] = useState(false), [wanted, setWanted] = useState<number[]>([]);
  const [receipt, setReceipt] = useState<ChapterPreviewReceipt | null>(null);
  const [candidates, setCandidates] = useState<Record<number, VerifiedChapterCandidate>>({});
  const [chosen, setChosen] = useState<number[]>([]);
  const [active, setActive] = useState<number | null>(null), [page, setPage] = useState(0);
  const [sealed, setSealed] = useState<{ decision: string; command: string } | null>(null);
  const [status, setStatus] = useState('');
  const receiptVersion = useRef(0), decisionVersion = useRef(0), fileVersions = useRef(new Map<number, number>());
  const eligible = report.entries.filter(reviewedChapter);
  const command = buildChapterCandidateCommand(source, scope, report, wanted);
  const view = active === null ? undefined : candidates[active];
  const pageCount = Math.max(1, Math.ceil(Math.max(view?.before.length ?? 0, view?.after.length ?? 0) / CHAPTER_PAGE));
  const decision = useMemo(() => chapterApprovalDecision(source, scope, report,
    chosen.flatMap(id => candidates[id] ? [candidates[id]] : [])), [source, scope, report, chosen, candidates]);

  function invalidateDecision() { decisionVersion.current++; setSealed(null); }
  function clearBundle() {
    receiptVersion.current++; fileVersions.current.clear(); setReceipt(null); setCandidates({});
    setChosen([]); setActive(null); setPage(0); invalidateDecision(); setStatus('');
  }

  async function loadReceipt(file?: File) {
    clearBundle();
    const token = receiptVersion.current;
    if (!file || !command) return;
    try {
      if (file.name !== 'receipt.json' || !file.size || file.size > CHAPTER_RECEIPT_MAX) throw new Error();
      const raw = await file.arrayBuffer();
      if (token !== receiptVersion.current) return;
      const verified = await verifyChapterPreviewReceipt(source, scope, report, wanted, raw);
      if (token !== receiptVersion.current) return;
      if (!verified) throw new Error();
      setReceipt(verified); setStatus('回执与所选章一致。仍需分别核对实际候选文件。');
    } catch { if (token === receiptVersion.current) setStatus('回执与本次原稿、章范围、报告或选章不符。'); }
  }
  async function loadCandidate(id: number, file?: File) {
    const token = receiptVersion.current, stamp = (fileVersions.current.get(id) ?? 0) + 1;
    fileVersions.current.set(id, stamp);
    invalidateDecision(); setStatus('');
    setCandidates(previous => { const next = { ...previous }; delete next[id]; return next; });
    setChosen(previous => previous.filter(chapter => chapter !== id));
    if (active === id) { setActive(null); setPage(0); }
    const current = () => token === receiptVersion.current && stamp === fileVersions.current.get(id);
    if (!file || !receipt) return;
    try {
      if (!file.size || file.size > CHAPTER_CANDIDATE_MAX) throw new Error();
      const raw = await file.arrayBuffer();
      if (!current()) return;
      const verified = await verifyChapterCandidate(source, receipt, id, file.name, raw);
      if (!current()) return;
      if (!verified) throw new Error();
      setCandidates(previous => ({ ...previous, [id]: verified })); setActive(id); setPage(0);
      setStatus('第 ' + id + ' 章实际候选字节已核对，尚未接受。');
    } catch { if (current()) setStatus('第 ' + id + ' 章的文件名、字节摘要、章名或正文变化未通过核对。'); }
  }
  async function seal(confirm: boolean) {
    invalidateDecision();
    const token = decisionVersion.current;
    if (!confirm || !decision) return;
    try {
      const sha = await hashChapterPreview(new TextEncoder().encode(decision).buffer);
      if (token !== decisionVersion.current) return;
      const commandText = buildPartialChapterApprovalCommand(source, scope, report, sha);
      if (!commandText) throw new Error();
      setSealed({ decision, command: commandText });
    } catch { if (token === decisionVersion.current) setStatus('无法准备当前决定或安全命令。'); }
  }
  function downloadDecision() {
    if (!sealed) return;
    const anchor = document.createElement('a');
    let url: string | undefined;
    try {
      url = URL.createObjectURL(new Blob([sealed.decision], { type: 'application/json;charset=utf-8' }));
      anchor.href = url; anchor.download = 'abf-partial-chapter-decision.json'; document.body.append(anchor); anchor.click();
      setStatus('已请求保存精确决定，未运行命令或合并稿件。');
    } catch { setStatus('请复制决定，另存为 UTF-8、无 BOM、原换行的 JSON。'); }
    finally { anchor.remove(); if (url) { const value = url; setTimeout(() => URL.revokeObjectURL(value), 1000); } }
  }

  if (!eligible.length) return <p>此报告没有完整、可进行后续核对的章节。</p>;
  return <section aria-label="逐章核对并准备局部候选">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) { clearBundle(); setWanted([]); }
      setOpen(!open);
    }}>逐章核对实际未批准候选</button>
    {open && <>
      <p>仅选择完整审阅的章节。手动命令会生成独立候选和回执，不修改原稿或合并全书。</p>
      <fieldset><legend>要求生成独立候选的章节</legend>{eligible.map(chapter =>
        <label key={chapter.ordinal}><input type="checkbox" name={'partial-chapter-wanted-' + chapter.ordinal}
          checked={wanted.includes(chapter.ordinal)} onChange={event => {
            const checked = event.currentTarget.checked;
            clearBundle(); setWanted(previous => checked ? [...previous, chapter.ordinal] : previous.filter(id => id !== chapter.ordinal));
          }} />第 {chapter.ordinal} 章</label>)}</fieldset>
      {command && <>
        <label>生成逐章候选和回执的命令 <textarea name="partial-chapter-preview-command" readOnly rows={4} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>实际 bundle 回执 receipt.json <input name="partial-chapter-receipt" type="file" accept=".json,application/json"
          onChange={event => { void loadReceipt(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
      </>}
      {receipt && <>
        <p style={{ overflowWrap: 'anywhere' }}>回执摘要：{receipt.sha}；回执本身不是接受决定。</p>
        <ol>{[...receipt.rows.values()].map(item => <li key={item.chapter.ordinal}>
          <label>第 {item.chapter.ordinal} 章实际候选 {item.name} <input type="file"
            name={'partial-chapter-candidate-' + item.chapter.ordinal} accept=".txt,text/plain" onChange={event => {
              void loadCandidate(item.chapter.ordinal, event.currentTarget.files?.[0]); event.currentTarget.value = '';
            }} /></label>
          {candidates[item.chapter.ordinal] && <button type="button" onClick={() => {
            setActive(item.chapter.ordinal); setPage(0);
          }}>查看第 {item.chapter.ordinal} 章</button>}
        </li>)}</ol>
      </>}
      {view && <>
        <h3>第 {view.chapter.ordinal} 章对照（第 {page + 1}/{pageCount} 页）</h3>
        <p>原文和候选按各自长度分页，不按同页对齐。这里只显示当前所选章。</p>
        <div style={grid}>
          <label>原始章 <textarea name="partial-chapter-before" rows={8} readOnly value={chapterPage(view.before, page)} /></label>
          <label>实际候选章 <textarea name="partial-chapter-after" rows={8} readOnly value={chapterPage(view.after, page)} /></label>
        </div>
        <button type="button" disabled={page <= 0} onClick={() => setPage(page - 1)}>上一页</button>
        <button type="button" disabled={page + 1 >= pageCount} onClick={() => setPage(page + 1)}>下一页</button>
        <label><input type="checkbox" name={'partial-chapter-accept-' + view.chapter.ordinal} checked={chosen.includes(view.chapter.ordinal)}
          onChange={event => {
            const checked = event.currentTarget.checked;
            invalidateDecision(); setChosen(previous => checked ? [...previous, view.chapter.ordinal] :
              previous.filter(id => id !== view.chapter.ordinal));
          }} />我已独立核对并接受第 {view.chapter.ordinal} 章的候选正文。</label>
      </>}
      {decision && <>
        <p>单独接受的章号：{[...chosen].sort((a,b) => a-b).join('、')}。其他章不会接受。</p>
        <label><input type="checkbox" name="partial-chapter-final-consent" checked={!!sealed}
          onChange={event => void seal(event.currentTarget.checked)} /> 只将明确接受的章正文写入一个新的局部副本，不覆盖原稿。</label>
      </>}
      {sealed && <>
        <label>局部候选决定 JSON <textarea name="partial-chapter-decision" rows={4} value={sealed.decision} readOnly
          onFocus={event => event.currentTarget.select()} /></label>
        <button type="button" onClick={downloadDecision}>下载精确决定 JSON</button>
        <label>手动生成局部副本 <textarea name="partial-chapter-approve-command" rows={4} value={sealed.command} readOnly
          onFocus={event => event.currentTarget.select()} /></label>
        <p>原名保存决定后再手动运行。Python 会重新核对并保留其他章节、章名及边界。不是整书清洗或发布许可。</p>
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

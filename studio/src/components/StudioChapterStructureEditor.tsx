import { useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import { prepareStudioChapterInsertion, prepareStudioChapterMerge, prepareStudioChapterSplit, suggestStudioChapterBalance, type ChapterMergePlan, type ChapterMergeRequest,
  type ChapterSplitPlan, type ChapterSplitRequest, type StudioSplitSuggestion,
  type ChapterInsertionPlan, type ChapterInsertionRequest } from '../core/studioChapterSplit';
import { useStudio } from '../state/store';
import type { BookAst, ChapterDto } from '../types';

export type ChapterStructureCommand = { kind: 'insert' | 'split' | 'merge'; source: BookAst; chapter: ChapterDto;
  current: () => boolean };
type Edit = { source: BookAst; chapter: ChapterDto; current: () => boolean; boundary: string; title: string };
type Undo = { source: BookAst; chapterId: string; kind: 'split' | 'merge' | 'insert'; anchorId?: string };
function excerpt(text: string) {
  let snippet = '', count = 0;
  for (const char of text) {
    if (count++ === 100) return snippet + '…';
    snippet += char;
  }
  return snippet || '（此块无文字）';
}

export function StudioChapterStructureEditor({ source, chapter, command, commitChapterSplit, commitChapterMerge, commitChapterInsertion, undoChapterStructure, onSelectChapter }: {
  source: BookAst; chapter?: ChapterDto; command?: ChapterStructureCommand | null;
  commitChapterSplit: (source: BookAst, request: ChapterSplitRequest) => ChapterSplitPlan | null;
  commitChapterMerge: (source: BookAst, request: ChapterMergeRequest) => ChapterMergePlan | null;
  commitChapterInsertion: (source: BookAst, request: ChapterInsertionRequest) => ChapterInsertionPlan | null;
  undoChapterStructure: (source: BookAst) => BookAst | null;
  onSelectChapter: (id: string) => void;
}) {
  const { busy, captureStudioBuild } = useStudio();
  const [edit, setEdit] = useState<Edit | null>(null);
  const [preview, setPreview] = useState<{ request: ChapterSplitRequest; left: ChapterDto; right: ChapterDto } | null>(null);
  const [status, setStatus] = useState('');
  const [insertion, setInsertion] = useState<{ source: BookAst; chapter: ChapterDto; current: () => boolean; title: string } | null>(null);
  const [insertionPreview, setInsertionPreview] = useState<{ request: ChapterInsertionRequest; plan: ChapterInsertionPlan } | null>(null);
  const [suggestion, setSuggestion] = useState<{ source: BookAst; chapter: ChapterDto;
    candidate: StudioSplitSuggestion; current: () => boolean } | null>(null);
  const [merge, setMerge] = useState<{ source: BookAst; request: ChapterMergeRequest; plan: ChapterMergePlan;
    current: () => boolean; consent: boolean } | null>(null);
  const [undo, setUndo] = useState<Undo | null>(null);
  const region = useRef<HTMLElement>(null);
  const consumedCommand = useRef<ChapterStructureCommand | null>(null);
  const undoGuard = useRef<{ undo: Undo; current: () => boolean } | null>(null);

  const active = edit?.source === source && edit.chapter === chapter && edit.current() ? edit : null;
  const activeInsertion = insertion?.source === source && insertion.chapter === chapter && insertion.current() ? insertion : null;
  const activeUndo = undo?.source === source && undo.chapterId === chapter?.id ? undo : null;
  const index = chapter ? source.chapters.indexOf(chapter) : -1;
  const nextChapter = index >= 0 ? source.chapters[index + 1] : undefined;
  const activeMerge = merge?.source === source && merge.request.leftId === chapter?.id && merge.current() ? merge : null;
  const activeSuggestion = suggestion?.source === source && suggestion.chapter === chapter && suggestion.current() ? suggestion : null;
  useLayoutEffect(() => { setEdit(null); setPreview(null); setMerge(null); setSuggestion(null); setInsertion(null); setInsertionPreview(null); }, [source, chapter]);
  useLayoutEffect(() => {
    if (!activeUndo) {
      undoGuard.current = null;
      if (undo) setUndo(null);
    } else if (undoGuard.current?.undo !== activeUndo) {
      undoGuard.current = { undo: activeUndo, current: captureStudioBuild() };
    }
  }, [activeUndo, undo, captureStudioBuild]);

  function prepare(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || !active?.current()) return;
    const index = Number(active.boundary) - 1;
    const firstRightBlock = active.chapter.blocks[index];
    if (!active.boundary.trim() || !firstRightBlock) {
      setStatus('请选择有效的拆分边界。'); setPreview(null); return;
    }
    const request: ChapterSplitRequest = { chapterId: active.chapter.id, firstRightIndex: index,
      firstRightBlock, newTitle: active.title };
    const plan = prepareStudioChapterSplit(source, request);
    if (!plan) {
      setStatus('无法预览：请填写新章名，并确认边界、章节标识和稿件范围有效。'); setPreview(null); return;
    }
    setStatus('');
    setPreview({ request, left: plan.left, right: plan.right });
  }

  function confirm() {
    if (busy || !active?.current() || !preview) return;
    const plan = commitChapterSplit(source, preview.request);
    if (!plan) { setStatus('稿件已改变，未拆分章节。'); return; }
    setUndo({ source: plan.next, chapterId: active.chapter.id, kind: 'split' });
    setEdit(null);
    setPreview(null);
    setStatus('已拆分章节，正文顺序不变。');
  }

  function checkBalance() {
    if (busy || !chapter) return;
    const current = captureStudioBuild();
    const candidate = suggestStudioChapterBalance(source, chapter);
    if (!current()) return;
    setSuggestion(candidate ? { source, chapter, candidate, current } : null);
    setStatus(candidate ? '' : '没有达到启发式条件且明确的拆分边界，未修改稿件。');
  }

  function useSuggestedBoundary() {
    if (busy || !activeSuggestion?.current()) return;
    const { candidate, chapter: selected } = activeSuggestion;
    if (selected.blocks[candidate.firstRightIndex] !== candidate.firstRightBlock) return;
    setEdit({ source, chapter: selected, current: activeSuggestion.current,
      boundary: String(candidate.firstRightIndex + 1), title: '' });
    setPreview(null);
    setSuggestion(null);
    setStatus('');
  }

  function prepareInsertion(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || !activeInsertion?.current() || !chapter) return;
    const newId = 'chapter-' + Array.from(crypto.getRandomValues(new Uint8Array(16)),
      byte => byte.toString(16).padStart(2, '0')).join('');
    const request = { after: chapter, title: activeInsertion.title, newId };
    const plan = prepareStudioChapterInsertion(source, request);
    if (!plan) {
      setInsertionPreview(null); setStatus('不能插入：请填写有效章名，并确认章节标识和稿件范围有效。'); return;
    }
    setStatus('');
    setInsertionPreview({ request, plan });
  }

  function confirmInsertion() {
    if (busy || !activeInsertion?.current() || !insertionPreview || !chapter) return;
    const plan = commitChapterInsertion(source, insertionPreview.request);
    if (!plan) { setStatus('稿件已改变，未插入新章。'); return; }
    setUndo({ source: plan.next, chapterId: plan.inserted.id, kind: 'insert', anchorId: chapter.id });
    setInsertion(null);
    setInsertionPreview(null);
    setStatus('已插入空白章节，可以在新章里新增段落。');
    onSelectChapter(plan.inserted.id);
  }

  function previewMerge() {
    if (busy || !chapter || !nextChapter) return;
    const request: ChapterMergeRequest = { leftId: chapter.id, rightChapter: nextChapter, keepRightTitleAsHeading: true };
    const plan = prepareStudioChapterMerge(source, request);
    if (!plan) { setStatus('无法预览合章：请检查两章的标识、章名或稿件范围。'); return; }
    setEdit(null);
    setPreview(null);
    setStatus('');
    setMerge({ source, request, plan, current: captureStudioBuild(), consent: false });
  }

  function confirmMerge() {
    if (busy || !activeMerge?.current() || !activeMerge.consent) return;
    const plan = commitChapterMerge(source, activeMerge.request);
    if (!plan) { setStatus('稿件已改变，未合并章节。'); return; }
    setUndo({ source: plan.next, chapterId: plan.left.id, kind: 'merge' });
    setMerge(null);
    setStatus('已合并相邻章节，后一章原章名保留为正文小标题。');
  }

  function openInsert() {
    if (busy || !chapter) return;
    setInsertion({ source, chapter, current: captureStudioBuild(), title: '' });
    setInsertionPreview(null); setSuggestion(null); setStatus('');
  }

  function openSplit() {
    if (busy || !chapter || chapter.blocks.length < 2) return;
    setEdit({ source, chapter, current: captureStudioBuild(), title: '', boundary: '' });
    setPreview(null); setStatus('');
  }

  useLayoutEffect(() => {
    if (!command || consumedCommand.current === command) return;
    consumedCommand.current = command;
    if (busy || command.source !== source || command.chapter !== chapter || !command.current()) return;
    if (active || activeMerge || activeInsertion) {
      setStatus('请先完成或取消当前章节操作。');
    } else if (command.kind === 'insert') openInsert();
    else if (command.kind === 'split') openSplit();
    else previewMerge();
    region.current?.focus();
  });

  return <section aria-label="章节结构编辑" ref={region} tabIndex={-1}>
    {!active && !activeMerge && !activeInsertion && chapter && <button type="button" className="abf-btn tiny"
      disabled={busy} onClick={openInsert}>在当前章后插入章节</button>}
    {activeInsertion && <form aria-label="插入空白章节" onSubmit={prepareInsertion}>
      <p>只插入空白章节，不更改现有章节内容或顺序。</p>
      <label>插入章名 <input maxLength={240} value={activeInsertion.title} onChange={event => {
        setInsertion({ ...activeInsertion, title: event.currentTarget.value });
        setInsertionPreview(null); setStatus('');
      }} /></label>
      <button type="submit" disabled={busy}>预览插入位置</button>
      <button type="button" onClick={() => { setInsertion(null); setInsertionPreview(null); setStatus(''); }}>取消插入章节</button>
      {insertionPreview && <section aria-label="插章预览">
        <p>插入到「{chapter?.title || '未命名章节'}」之后，第 {insertionPreview.plan.position} 章：
          {insertionPreview.plan.inserted.title} · 空白正文。</p>
        <button type="button" disabled={busy} onClick={confirmInsertion}>确认插入空白章节</button>
      </section>}
    </form>}

    {!active && !activeMerge && !activeInsertion && chapter && chapter.blocks.length > 1 &&
      <button type="button" className="abf-btn tiny" disabled={busy} onClick={openSplit}>拆分当前章</button>}
    {!active && !activeMerge && !activeInsertion && chapter && source.chapters.length >= 5 && chapter.blocks.length > 1 &&
      <button type="button" className="abf-btn tiny" disabled={busy} onClick={checkBalance}>检查拆章建议</button>}
    {!active && !activeMerge && !activeInsertion && activeSuggestion && <section aria-label="拆章建议">
      <p>启发式建议：本章 {activeSuggestion.candidate.chapterSize} 字符，其他章节长度中位数为 {activeSuggestion.candidate.peerMedian}。</p>
      <p>可考虑在第 {activeSuggestion.candidate.firstRightIndex + 1} 块的已有标题前拆分：
        {excerpt(activeSuggestion.candidate.firstRightBlock.text)}</p>
      <p>只参考章节长度和已有标题，不判断语义；不会自动拆章。</p>
      <button type="button" disabled={busy} onClick={useSuggestedBoundary}>使用建议边界</button>
      <button type="button" onClick={() => setSuggestion(null)}>忽略拆章建议</button>
    </section>}
    {active && <form aria-label="拆分当前章" onSubmit={prepare}>
      <p>拆分只移动已有内容块，不添加或改写正文。原章名保留，新章名由你填写。</p>
      <label>新章从第几块开始 <input type="number" min={2} max={active.chapter.blocks.length} step={1}
        value={active.boundary} onChange={event => {
          setEdit({ ...active, boundary: event.currentTarget.value }); setPreview(null); setStatus('');
        }} /></label>
      <label>新章名 <input maxLength={240} value={active.title} onChange={event => {
        setEdit({ ...active, title: event.currentTarget.value }); setPreview(null); setStatus('');
      }} /></label>
      <button type="submit" disabled={busy}>预览拆分</button>
      <button type="button" onClick={() => { setEdit(null); setPreview(null); setStatus(''); }}>取消拆分</button>
      {preview && <section aria-label="拆章预览">
        <p>原章保留：{preview.left.title || '（未命名）'} · 第 1–{preview.left.blocks.length} 块</p>
        <p>原章末块：{excerpt(preview.left.blocks[preview.left.blocks.length-1].text)}</p>
        <p>新章：{preview.right.title} · 原第 {preview.left.blocks.length+1}–{active.chapter.blocks.length} 块</p>
        <p>新章首块：{excerpt(preview.right.blocks[0].text)}</p>
        <button type="button" disabled={busy} onClick={confirm}>确认拆分章节</button>
      </section>}
    </form>}
    {!active && !activeMerge && !activeInsertion && nextChapter &&
      <button type="button" className="abf-btn tiny" disabled={busy} onClick={previewMerge}>预览与下一章合并</button>}
    {activeMerge && <section aria-label="合章预览">
      <p>保留当前章：{activeMerge.plan.left.title || '（未命名）'} · {activeMerge.plan.left.blocks.length} 块</p>
      <p>当前章末：{excerpt(activeMerge.plan.left.blocks[activeMerge.plan.left.blocks.length - 1]?.text ?? '')}</p>
      <p>紧接下一章：{activeMerge.plan.right.title} · {activeMerge.plan.right.blocks.length} 块</p>
      <p>下一章首：{excerpt(activeMerge.plan.right.blocks[0]?.text ?? '')}</p>
      <p>原标题将原样成为合并处的二级标题：{activeMerge.plan.heading.text}。</p>
      <p>已有正文不改写。因为章名移入正文，统计会增加 1 块、{activeMerge.plan.next.word_count - source.word_count} 个字符。</p>
      <label><input type="checkbox" checked={activeMerge.consent} onChange={event => {
        if (activeMerge.current()) setMerge({ ...activeMerge, consent: event.currentTarget.checked });
      }} />同意把下一章原标题保留为正文二级标题</label>
      <button type="button" disabled={busy || !activeMerge.consent} onClick={confirmMerge}>确认合并相邻章节</button>
      <button type="button" onClick={() => { setMerge(null); setStatus(''); }}>取消合章</button>
    </section>}
    {activeUndo && undoGuard.current?.current() !== false && <button type="button" disabled={busy} onClick={() => {
      if (busy || undoGuard.current?.undo !== activeUndo || !undoGuard.current.current()) return;
      if (undoChapterStructure(source)) {
        setStatus(activeUndo.kind === 'split' ? '已撤销拆章。' : activeUndo.kind === 'merge' ? '已撤销合章。' : '已撤销插入章节。');
        if (activeUndo.anchorId) onSelectChapter(activeUndo.anchorId);
      }
      setUndo(null);
    }} >{activeUndo.kind === 'split' ? '撤销拆章' : activeUndo.kind === 'merge' ? '撤销合章' : '撤销插入章节'}</button>}
    {status && <p role="status">{status}</p>}
  </section>;
}

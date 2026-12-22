import { useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import { searchStudioDraft, MAX_DRAFT_QUERY, type DraftSearchHit, type DraftSearchResults, type DraftSearchTarget } from '../core/studioDraftSearch';
import type { BookAst, BlockDto } from '../types';
import { useStudio } from '../state/store';
import { DraftBatchReplace } from './DraftBatchReplace';

type Run = { source: BookAst; current: () => boolean; results: DraftSearchResults };
type Undo = { ast: BookAst; hit: DraftSearchHit; block: BlockDto; text: string };

function focusResult(button: HTMLButtonElement, current: () => boolean) {
  return () => {
    if (!button.isConnected || !current()) return false;
    button.focus();
    return button.ownerDocument.activeElement === button;
  };
}

export function DraftSearch({ source, captureRevision, onSelect }: {
  source: BookAst;
  captureRevision: () => () => boolean;
  onSelect: (target: DraftSearchTarget) => void;
}) {
  const { busy, commitOutlineEdit } = useStudio();
  const input = useRef<HTMLInputElement>(null);
  const runRevision = useRef(0);
  const [run, setRun] = useState<Run | null>(null);
  const [choice, setChoice] = useState<DraftSearchHit | null>(null);
  const [replacement, setReplacement] = useState('');
  const [proposal, setProposal] = useState<{ hit: DraftSearchHit; block: BlockDto; text: string; current: () => boolean } | null>(null);
  const [undo, setUndo] = useState<Undo | null>(null);
  const undoRevision = useRef<{ undo: Undo; current: () => boolean } | null>(null);

  useLayoutEffect(() => {
    setRun(null);
    setChoice(null);
    setProposal(null);
    return () => { runRevision.current++; };
  }, [source]);
  const currentRun = run?.source === source && run.current() ? run : null;
  const activeUndo = undo?.ast === source ? undo : null;
  useLayoutEffect(() => {
    if (!activeUndo) {
      undoRevision.current = null;
      if (undo) setUndo(null);
    } else if (undoRevision.current?.undo !== activeUndo) {
      undoRevision.current = { undo: activeUndo, current: captureRevision() };
    }
  }, [activeUndo, captureRevision, undo]);

  function activeBlock(hit: DraftSearchHit) {
    const chapters = source.chapters.filter(chapter => chapter.id === hit.chapterId);
    return chapters.length === 1 ? chapters[0].blocks[hit.blockIndex] : undefined;
  }

  function previewReplacement() {
    if (!currentRun?.current() || !choice || replacement.length > 240 || busy) return;
    const block = activeBlock(choice);
    const { offset, literal } = choice;
    if (!block || block.text.length > 1_000_000 || replacement === literal ||
        block.text.slice(offset, offset + literal.length) !== literal ||
        /^[\uDC00-\uDFFF]$/.test(block.text[offset] ?? '') ||
        /^[\uDC00-\uDFFF]$/.test(block.text[offset + literal.length] ?? '')) return;
    setProposal({ hit: choice, block, text: replacement, current: currentRun.current });
  }

  function confirmReplacement() {
    if (!proposal?.current() || busy || activeBlock(proposal.hit) !== proposal.block) return;
    const { hit, block, text } = proposal;
    if (block.text.slice(hit.offset, hit.offset + hit.literal.length) !== hit.literal) return;
    const changed = block.text.slice(0, hit.offset) + text + block.text.slice(hit.offset + hit.literal.length);
    const next = commitOutlineEdit({ sourceAst: source, chapterId: hit.chapterId, blockIndex: hit.blockIndex, block, text: changed });
    const after = next?.chapters.find(ch => ch.id === hit.chapterId)?.blocks[hit.blockIndex];
    if (next && after) setUndo({ ast: next, hit, block: after, text: block.text });
    setProposal(null);
  }

  function undoReplacement() {
    if (!activeUndo || busy || undoRevision.current?.undo !== activeUndo || !undoRevision.current.current()) return;
    const { hit, block, text } = activeUndo;
    if (activeBlock(hit) !== block) return;
    setUndo(null);
    commitOutlineEdit({ sourceAst: source, chapterId: hit.chapterId, blockIndex: hit.blockIndex, block, text });
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const revision = ++runRevision.current;
    setChoice(null);
    setProposal(null);
    const value = input.current?.value ?? '';
    if (!value.trim() || value.length > MAX_DRAFT_QUERY) { setRun(null); return; }
    const workspaceCurrent = captureRevision();
    const current = () => runRevision.current === revision && workspaceCurrent();
    const results = searchStudioDraft(source, value);
    if (current()) setRun({ source, current, results });
  }

  return <form aria-label="查找当前书稿" className="abf-draft-search" onSubmit={submit}>
    <label>查找当前书稿 <input type="search" ref={input} maxLength={MAX_DRAFT_QUERY}
      required onInput={() => { runRevision.current++; setRun(null); setChoice(null); setProposal(null); }} /></label>
    <button className="abf-btn" type="submit">查找</button>
    <p role="status" className="abf-hint">{currentRun
      ? '找到 ' + currentRun.results.hits.length + ' 个命中块。' +
        (currentRun.results.limited ? '已到扫描或结果上限，未显示部分不等于没有匹配。' : '')
      : '按原文查找；只定位，不自动修改。'}
    </p>
    {currentRun && <ol className="abf-draft-search-results">
      {currentRun.results.hits.map(hit => <li key={JSON.stringify([hit.chapterId, hit.blockIndex])}>
        <button className="abf-btn" data-draft-locate type="button" onClick={event => {
          const current = currentRun.current;
          if (current()) onSelect({
            ...hit, source, current, returnToResult: focusResult(event.currentTarget, current),
          });
        }}>{hit.chapterTitle} · 第 {hit.blockIndex + 1} 块：{hit.snippet}</button>
        <button className="abf-btn tiny" type="button" disabled={busy} onClick={() => {
          if (currentRun.current()) { setChoice(hit); setReplacement(''); setProposal(null); }
        }}>替换此块的首处匹配</button>
      </li>)}
    </ol>}
    {currentRun && choice && <section aria-label="预览单处替换">
      <p>{choice.chapterTitle} · 第 {choice.blockIndex + 1} 块：{choice.snippet}</p>
      <label>替换为 <input value={replacement} maxLength={240} onChange={event => {
        setReplacement(event.currentTarget.value); setProposal(null);
      }} onKeyDown={event => { if (event.key === 'Enter') event.preventDefault(); }} /></label>
      <button type="button" disabled={busy || replacement === choice.literal ||
        (activeBlock(choice)?.text.length ?? Infinity) > 1_000_000} onClick={previewReplacement}>预览替换</button>
      <button type="button" onClick={() => { setChoice(null); setProposal(null); }}>取消替换</button>
      {proposal?.current() && <div>
        <p>原文：<del>{proposal.hit.literal}</del></p>
        <p>替换后：{proposal.text ? <ins>{proposal.text}</ins> : '删除这一次匹配'}</p>
        <button type="button" disabled={busy} onClick={confirmReplacement}>确认这一次替换</button>
      </div>}
    </section>}
    <DraftBatchReplace source={source} run={currentRun} captureRevision={captureRevision} />
    {activeUndo && undoRevision.current?.current() !== false && <button type="button" disabled={busy}
      onClick={undoReplacement}>撤销上次单处替换</button>}
  </form>;
}

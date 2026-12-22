import { useLayoutEffect, useRef, useState } from 'react';
import type { BookAst } from '../types';
import { type DraftBlockEdit, useStudio } from '../state/store';
import type { DraftSearchHit, DraftSearchResults } from '../core/studioDraftSearch';

type SearchRun = { current: () => boolean; results: DraftSearchResults };
type Undo = { source: BookAst; edits: DraftBlockEdit[] };
const LIMIT = 8;
const MAX_UNITS = 2_000_000;
const splitsSurrogate = (text: string, index: number) => /^[\uDC00-\uDFFF]$/.test(text[index] ?? '');

function target(source: BookAst, hit: DraftSearchHit) {
  let found;
  for (const chapter of source.chapters) {
    if (chapter.id !== hit.chapterId) continue;
    if (found) return undefined;
    found = chapter;
  }
  return found?.blocks[hit.blockIndex];
}

export function DraftBatchReplace({ source, run, captureRevision }: {
  source: BookAst; run: SearchRun | null; captureRevision: () => () => boolean;
}) {
  const { busy, commitDraftBlockBatch } = useStudio();
  const [selected, setSelected] = useState<DraftSearchHit[]>([]);
  const [replacement, setReplacement] = useState('');
  const [notice, setNotice] = useState('');
  const [preview, setPreview] = useState<{ hits: DraftSearchHit[]; edits: DraftBlockEdit[]; current: () => boolean } | null>(null);
  const [undo, setUndo] = useState<Undo | null>(null);
  const undoRevision = useRef<{ undo: Undo; current: () => boolean } | null>(null);
  const activeUndo = undo?.source === source ? undo : null;
  useLayoutEffect(() => {
    setSelected([]); setPreview(null); setNotice('');
  }, [source, run]);
  useLayoutEffect(() => {
    if (!activeUndo) {
      undoRevision.current = null;
      if (undo) setUndo(null);
    } else if (undoRevision.current?.undo !== activeUndo) {
      undoRevision.current = { undo: activeUndo, current: captureRevision() };
    }
  }, [activeUndo, undo, captureRevision]);

  function prepare() {
    if (!run?.current() || busy || selected.length < 2 || selected.length > LIMIT || replacement.length > 240) return;
    let units = 0;
    const edits: DraftBlockEdit[] = [];
    for (const hit of selected) {
      const { offset, literal, chapterId, blockIndex } = hit;
      const block = target(source, hit);
      if (!block || offset < 0 || literal === replacement ||
          block.text.slice(offset, offset + literal.length) !== literal ||
          splitsSurrogate(block.text, offset) || splitsSurrogate(block.text, offset + literal.length) ||
          (units += block.text.length * 2 - literal.length + replacement.length) > MAX_UNITS) {
        setPreview(null); setNotice('选中的原文不再匹配、没有变化，或超过批量替换上限。未修改草稿。'); return;
      }
      edits.push({ chapterId, blockIndex, block, text: block.text.slice(0, offset) + replacement +
        block.text.slice(offset + literal.length) });
    }
    setNotice('');
    setPreview({ hits: selected, edits, current: run.current });
  }

  function confirm() {
    if (!preview?.current() || busy) return;
    const next = commitDraftBlockBatch(source, preview.edits);
    if (next) {
      const edits = preview.edits.map((edit, i) => ({ ...edit,
        block: target(next, preview.hits[i])!, text: edit.block.text }));
      setUndo({ source: next, edits });
    } else setNotice('所选原文已变化，未修改任何内容。');
    setPreview(null);
  }

  function rollback() {
    if (!activeUndo || busy || undoRevision.current?.undo !== activeUndo || !undoRevision.current.current()) return;
    commitDraftBlockBatch(source, activeUndo.edits);
    setUndo(null);
  }

  return <>
    {run && run.results.hits.length >= 2 && <details>
      <summary>审阅多处替换（最多 8 处）</summary>
      <fieldset disabled={busy}>
        <legend>手动选择 2–8 个文本块；每块只替换首处匹配</legend>
        {run.results.hits.map(hit => <label style={{ display: 'block' }} key={JSON.stringify([hit.chapterId, hit.blockIndex])}>
          <input type="checkbox" checked={selected.includes(hit)} disabled={!selected.includes(hit) && selected.length >= LIMIT}
            onChange={event => {
              if (!run.current()) return;
              const selectedNow = event.currentTarget.checked;
              setSelected(old => selectedNow ? old.length < LIMIT ? [...old, hit] : old : old.filter(value => value !== hit));
              setPreview(null); setNotice('');
            }} /> {hit.chapterTitle} · 第 {hit.blockIndex + 1} 块：{hit.snippet}
        </label>)}
        <label>批量替换为 <input maxLength={240} value={replacement} onChange={event => {
          setReplacement(event.currentTarget.value); setPreview(null); setNotice('');
        }} onKeyDown={event => { if (event.key === 'Enter') event.preventDefault(); }} /></label>
        <button type="button" disabled={selected.length < 2} onClick={prepare}>预览所选替换</button>
      </fieldset>
      {preview?.current() && <section aria-label="批量替换预览">
        <p>将一次修改以下 {preview.hits.length} 处，不会改动其他匹配。</p>
        <ol>{preview.hits.map(hit => <li key={JSON.stringify([hit.chapterId, hit.blockIndex])}>
          {hit.chapterTitle} · 第 {hit.blockIndex + 1} 块：{hit.snippet}
          <p><del>{hit.literal}</del> → {replacement ? <ins>{replacement}</ins> : '删除这处匹配'}</p>
        </li>)}</ol>
        <button type="button" disabled={busy} onClick={confirm}>确认所选替换</button>
        <button type="button" onClick={() => setPreview(null)}>取消批量替换</button>
      </section>}
      {notice && <p role="status">{notice}</p>}
    </details>}
    {activeUndo && undoRevision.current?.current() !== false && <button type="button" disabled={busy}
      onClick={rollback}>撤销整批替换</button>}
  </>;
}

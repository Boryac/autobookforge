import { useLayoutEffect, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import type { BookAst } from '../types';
import { maxBatchMoveChapters, prepareStudioChapterBatchMove, type ChapterBatchMoveRequest } from '../core/studioChapterBatchMove';

type Proposal = { request: ChapterBatchMoveRequest; next: BookAst };
type Form = { source: BookAst; current: () => boolean; selected: string[]; after: string; proposal?: Proposal };

export function StudioChapterBatchMove({ source }: { source: BookAst }) {
  const { busy, captureStudioBuild, commitChapterBatchMove, undoChapterStructure } = useStudio();
  const [form, setForm] = useState<Form | null>(null);
  const [undo, setUndo] = useState<BookAst | null>(null);
  const [message, setMessage] = useState('');
  const undoGuard = useRef<{ source: BookAst; current: () => boolean } | null>(null);
  useLayoutEffect(() => {
    if (undo === source && undoGuard.current?.source !== source)
      undoGuard.current = { source, current: captureStudioBuild() };
  }, [source, undo, captureStudioBuild]);
  const active = form?.source === source && form.current() ? form : null;
  const valid = source.chapters.length >= 3 && source.chapters.length <= maxBatchMoveChapters &&
    new Set(source.chapters.map(ch => ch.id)).size === source.chapters.length &&
    source.chapters.every(ch => ch.id.trim());
  if (!valid) return null;
  const label = (title: string, index: number) => `${index + 1}. ${title || '无标题章节'}`;

  return <section aria-label="批量移动章节">
    {!active && <button type="button" disabled={busy} onClick={() => {
      setForm({ source, current: captureStudioBuild(), selected: [], after: '' }); setMessage('');
    }}>批量移动章节</button>}
    {active && <>
      <p>选择 2–4 章，将它们按原有相对顺序移到一章之后。不会修改正文。</p>
      <fieldset disabled={busy}><legend>要移动的章节</legend>
        {source.chapters.map((chapter, index) => {
          const checked = active.selected.includes(chapter.id);
          return <label key={chapter.id} style={{ display: 'block' }}>
            <input type="checkbox" checked={checked} disabled={!checked && active.selected.length >= 4}
              onChange={() => {
                if (!active.current()) return;
                const selected = checked ? active.selected.filter(id => id !== chapter.id) : [...active.selected, chapter.id];
                setForm({ ...active, selected, after: selected.includes(active.after) ? '' : active.after, proposal: undefined });
                setMessage('');
              }} />{label(chapter.title, index)}
          </label>;
        })}
      </fieldset>
      <label>移到此章之后 <select value={active.after} disabled={busy} onChange={event => {
        if (!active.current()) return;
        setForm({ ...active, after: event.currentTarget.value, proposal: undefined }); setMessage('');
      }}>
        <option value="">请选择位置</option>
        {source.chapters.map((chapter, index) => !active.selected.includes(chapter.id) &&
          <option key={chapter.id} value={chapter.id}>{label(chapter.title, index)}</option>)}
      </select></label>
      <button type="button" disabled={busy || active.selected.length < 2 || !active.after} onClick={() => {
        if (!active.current()) return;
        const request = { selected: active.selected, after: active.after };
        const next = prepareStudioChapterBatchMove(source, request);
        setForm({ ...active, proposal: next ? { request, next } : undefined });
        setMessage(next ? '' : '顺序不会变化，未移动。');
      }}>预览章节新顺序</button>
      <button type="button" onClick={() => { setForm(null); setMessage(''); }}>取消批量移动</button>
      {active.proposal && <section aria-label="章节新顺序">
        <ol>{active.proposal.next.chapters.map(chapter =>
          <li key={chapter.id}>{chapter.title || '无标题章节'}
            {active.selected.includes(chapter.id) ? '（移动）' : chapter.id === active.after ? '（目标位置）' : ''}
          </li>)}</ol>
        <button type="button" disabled={busy} onClick={() => {
          if (busy || !active.current() || !active.proposal) return;
          const next = commitChapterBatchMove(source, active.proposal.request);
          if (!next) return;
          setUndo(next); setForm(null); setMessage('已移动所选章节。');
        }}>确认批量移动</button>
      </section>}
    </>}
    {undo === source && undoGuard.current?.current() !== false && <button type="button" disabled={busy} onClick={() => {
      if (busy || undoGuard.current?.source !== source || !undoGuard.current.current()) return;
      if (undoChapterStructure(source)) setMessage('已恢复原章节顺序。');
      setUndo(null);
    }}>撤销批量移动</button>}
    {message && <p role="status">{message}</p>}
  </section>;
}

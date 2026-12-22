import { useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import type { BookAst, ChapterDto } from '../types';
import { useStudio } from '../state/store';

type Edit = { source: BookAst; chapter: ChapterDto; current: () => boolean; text: string };
type Undo = { source: BookAst; chapterId: string };

export function StudioParagraphAppender({ source, chapter }: { source: BookAst; chapter?: ChapterDto }) {
  const { busy, captureStudioBuild, appendAuthoredParagraph, undoChapterStructure } = useStudio();
  const [editing, setEditing] = useState<Edit | null>(null);
  const [undo, setUndo] = useState<Undo | null>(null);
  const [status, setStatus] = useState('');
  const guard = useRef<{ undo: Undo; current: () => boolean } | null>(null);
  const active = editing?.source === source && editing.chapter === chapter && editing.current() ? editing : null;
  const currentUndo = undo?.source === source && undo.chapterId === chapter?.id ? undo : null;
  useLayoutEffect(() => { setEditing(null); }, [source, chapter]);
  useLayoutEffect(() => {
    if (!currentUndo) {
      guard.current = null;
      if (undo) setUndo(null);
    } else if (guard.current?.undo !== currentUndo) {
      guard.current = { undo: currentUndo, current: captureStudioBuild() };
    }
  }, [currentUndo, undo, captureStudioBuild]);

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || !active?.current()) return;
    const next = appendAuthoredParagraph(source, active.chapter.id, active.text);
    if (!next) {
      setStatus('未追加段落。请输入有效的段落，单段最多 20,000 字符。');
      return;
    }
    setUndo({ source: next, chapterId: active.chapter.id });
    setEditing(null);
    setStatus('段落已追加到当前章末。');
  }

  if (!chapter) return null;
  return <section aria-label="追加作者段落">
    {!active && <button type="button" className="abf-btn tiny" disabled={busy} onClick={() => {
      setEditing({ source, chapter, current: captureStudioBuild(), text: '' });
      setStatus('');
    }}>在章末新增段落</button>}
    {active && <form aria-label="新增段落" onSubmit={submit}>
      <p>追加到「{chapter.title || '未命名章节'}」末尾，不改变已有段落。</p>
      <label>段落正文 <textarea value={active.text} maxLength={20_000} rows={4} onChange={event => {
        if (!active.current()) return;
        setEditing({ ...active, text: event.currentTarget.value }); setStatus('');
      }} /></label>
      <button type="submit" disabled={busy || !active.text.trim()}>确认新增段落</button>
      <button type="button" onClick={() => { setEditing(null); setStatus(''); }}>取消新增段落</button>
    </form>}
    {currentUndo && guard.current?.current() !== false && <button type="button" disabled={busy} onClick={() => {
      if (busy || guard.current?.undo !== currentUndo || !guard.current.current()) return;
      if (undoChapterStructure(source)) setStatus('已撤销新增段落。');
      setUndo(null);
    }}>撤销新增段落</button>}
    {status && <p role="status">{status}</p>}
  </section>;
}

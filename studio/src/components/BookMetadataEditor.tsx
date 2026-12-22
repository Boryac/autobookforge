import { useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import { useStudio, type BookMetadataEdit } from '../state/store';
import type { BookAst } from '../types';

import { validateStudioBookMetadata, type StudioBookMetadataFields as Fields } from '../core/studioBookMetadata';
type Undo = { source: BookAst; previous: BookMetadataEdit };
const initial = (source: BookAst): Fields => ({
  title: source.title, author: source.author ?? '', language: source.language ?? '',
});

export function BookMetadataEditor({ source }: { source: BookAst }) {
  const { captureStudioBuild, commitBookMetadata, busy } = useStudio();
  const [edit, setEdit] = useState<{ source: BookAst; current: () => boolean; fields: Fields } | null>(null);
  const [message, setMessage] = useState('');
  const [undo, setUndo] = useState<Undo | null>(null);
  const undoGuard = useRef<{ undo: Undo; current: () => boolean } | null>(null);
  const active = edit?.source === source && edit.current() ? edit : null;
  const activeUndo = undo?.source === source ? undo : null;

  useLayoutEffect(() => {
    if (!activeUndo) {
      undoGuard.current = null;
      if (undo) setUndo(null);
    } else if (undoGuard.current?.undo !== activeUndo) {
      undoGuard.current = { undo: activeUndo, current: captureStudioBuild() };
    }
  }, [activeUndo, captureStudioBuild, undo]);

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || !active?.current()) return;
    let metadata: BookMetadataEdit;
    try { metadata = validateStudioBookMetadata(active.fields); }
    catch (error) { setMessage((error as Error).message); return; }
    if (metadata.title === source.title && metadata.author === (source.author ?? undefined) &&
        metadata.language === (source.language ?? undefined)) {
      setMessage('书目信息没有变化。');
      return;
    }
    const next = commitBookMetadata(source, metadata);
    if (!next) return;
    setUndo({ source: next, previous: { title: source.title, author: source.author, language: source.language } });
    setEdit(null);
    setMessage('已更新当前稿件的书目信息。');
  }

  function update(field: keyof Fields, value: string) {
    if (!active?.current()) return;
    setEdit({ ...active, fields: { ...active.fields, [field]: value } });
    setMessage('');
  }

  return <section aria-label="稿件书目信息">
    <dl>
      <dt>书名</dt><dd>{source.title || '未填写'}</dd>
      <dt>作者</dt><dd>{source.author || '未填写'}</dd>
      <dt>语言</dt><dd>{source.language || '未指定'}</dd>
    </dl>
    <p className="abf-hint">这些字段随当前稿件交给导出流程，不会分配 ISBN、生成版权声明或授予出版权限。</p>
    {!active && <button type="button" className="abf-btn tiny" disabled={busy} onClick={() => {
      setEdit({ source, current: captureStudioBuild(), fields: initial(source) }); setMessage('');
    }}>编辑书目信息</button>}
    {active && <form aria-label="编辑书目信息" onSubmit={submit}>
      <label>书名 <input maxLength={240} value={active.fields.title}
        onChange={event => update('title', event.currentTarget.value)} /></label>
      <label>作者署名 <input maxLength={160} value={active.fields.author}
        onChange={event => update('author', event.currentTarget.value)} /></label>
      <label>语言标签 <input maxLength={35} value={active.fields.language} placeholder="zh-CN"
        onChange={event => update('language', event.currentTarget.value)} /></label>
      <button type="submit" disabled={busy}>应用书目信息</button>
      <button type="button" onClick={() => { setEdit(null); setMessage(''); }}>取消编辑书目信息</button>
    </form>}
    {activeUndo && undoGuard.current?.current() !== false && <button type="button" disabled={busy} onClick={() => {
      if (busy || undoGuard.current?.undo !== activeUndo || !undoGuard.current.current()) return;
      if (commitBookMetadata(source, activeUndo.previous)) setMessage('已撤销书目信息修改。');
      setUndo(null);
    }}>撤销书目信息修改</button>}
    {message && <p role="status">{message}</p>}
  </section>;
}

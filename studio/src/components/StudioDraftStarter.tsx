import { useLayoutEffect, useState, type FormEvent } from 'react';
import { DEFAULT_OPTIONS, useStudio } from '../state/store';
import { StudioNativeProjectStarter } from './StudioNativeProjectStarter';
import { StudioNativeSeriesResolver } from './StudioNativeSeriesResolver';
import { StudioNativeEditionLineage } from './StudioNativeEditionLineage';
import { validateStudioBookMetadata, type StudioBookMetadataFields } from '../core/studioBookMetadata';
import type { BookAst } from '../types';

type FormFields = StudioBookMetadataFields & { chapterTitle: string };
type DraftForm = { current: () => boolean; fields: FormFields };

export function StudioDraftStarter({ apply }: { apply: (ast: BookAst) => void }) {
  const { ast, dirty, busy, captureStudioBuild, setOptions } = useStudio();
  const [editing, setEditing] = useState<DraftForm | null>(null);
  const [preview, setPreview] = useState<BookAst | null>(null);
  const [message, setMessage] = useState('');
  useLayoutEffect(() => { setEditing(null); setPreview(null); setMessage(''); }, [ast]);
  const active = editing?.current() ? editing : null;

  function update(key: keyof FormFields, value: string) {
    if (!active?.current()) return;
    setEditing({ ...active, fields: { ...active.fields, [key]: value } });
    setPreview(null); setMessage('');
  }

  function prepare(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!active?.current() || busy) return;
    try {
      const metadata = validateStudioBookMetadata(active.fields);
      const chapterTitle = active.fields.chapterTitle.trim();
      if (!chapterTitle || chapterTitle.length > 240 || /[\u0000-\u001f\u007f]/.test(chapterTitle))
        throw new Error('请输入 1–240 个字符的首章名，不要使用控制字符。');
      const id = 'chapter-' + Array.from(crypto.getRandomValues(new Uint8Array(16)), byte => byte.toString(16).padStart(2, '0')).join('');
      setPreview({ ...metadata, source_kind: 'studio', total_blocks: 0, word_count: 0,
        chapters: [{ id, title: chapterTitle, word_count: 0, blocks: [] }] });
      setMessage('');
    } catch (error) {
      setPreview(null);
      setMessage((error as Error).message);
    }
  }

  function confirm() {
    if (busy || !active?.current() || !preview) return;
    setEditing(null);
    setPreview(null);
    setOptions({ commercial: DEFAULT_OPTIONS.commercial, allow_noncommercial: DEFAULT_OPTIONS.allow_noncommercial });
    apply(preview);
  }

  return <section aria-label="新建 Studio 稿件">
    {!active && <button type="button" className="abf-btn tiny" disabled={busy} onClick={() => {
      setEditing({ current: captureStudioBuild(), fields: { title: '', author: '', language: '', chapterTitle: '' } });
      setPreview(null); setMessage('');
    }}>新建空白稿件</button>}
    {active && <form aria-label="新建空白稿件" onSubmit={prepare}>
      <p>只在当前工作台创建一个空章，不写文件、不生成正文。</p>
      <label>书名 <input value={active.fields.title} maxLength={240} onChange={event => update('title', event.currentTarget.value)} /></label>
      <label>作者署名（可空） <input value={active.fields.author} maxLength={160} onChange={event => update('author', event.currentTarget.value)} /></label>
      <label>语言标签（可空） <input value={active.fields.language} maxLength={35} placeholder="zh-CN"
        onChange={event => update('language', event.currentTarget.value)} /></label>
      <label>首章名 <input value={active.fields.chapterTitle} maxLength={240} onChange={event => update('chapterTitle', event.currentTarget.value)} /></label>
      <button type="submit" disabled={busy}>预览空白稿件</button>
      <button type="button" onClick={() => { setEditing(null); setPreview(null); setMessage(''); }}>取消新建稿件</button>
      {preview && <section aria-label="空白稿件预览">
        <p>《{preview.title}》 · {preview.author || '未填写署名'} · {preview.language || '未指定语言'}</p>
        <p>首章：{preview.chapters[0].title} · 正文为空</p>
        {ast && <p>{dirty ? '当前稿件有未保存的编辑，新建会替换这些编辑。' : '新建会替换工作台当前稿件，不会改动已有文件。'}</p>}
        <button type="button" disabled={busy} onClick={confirm}>确认新建空白稿件</button>
      </section>}
      {message && <p role="status">{message}</p>}
    </form>}
    <StudioNativeProjectStarter />
    <StudioNativeSeriesResolver />
    <StudioNativeEditionLineage />
  </section>;
}

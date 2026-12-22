import { useLayoutEffect, useRef, useState } from 'react';
import { compositionDraftRows, MAX_COMPOSITION_TXT_BYTES, verifyCompositionOriginal } from '../core/authoredCompositionManifest';
import { buildLessonManifest, LESSON_PNG_MAX, verifyLessonImage, type VerifiedLessonImage } from '../core/studioIllustratedLesson';
import type { BookAst, ChapterDto } from '../types';
import { useStudio } from '../state/store';
import { StudioPythonPreviewHandoff } from './StudioPythonPreviewHandoff';

export function StudioIllustratedLesson({ ast, chapter }: { ast: BookAst; chapter?: ChapterDto }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const allowed = !dirty && importOrigin === 'desktop-local' && ast.source_kind === 'txt' && !!chapter;
  const [open, setOpen] = useState(false), [status, setStatus] = useState('');
  const [source, setSource] = useState<{ name: string; rows: string[][]; current: () => boolean } | null>(null);
  const [image, setImage] = useState<VerifiedLessonImage | null>(null);
  const [position, setPosition] = useState(''), [alt, setAlt] = useState(''), [caption, setCaption] = useState('');
  const [saved, setSaved] = useState(false);
  const generation = useRef(0), imageAttempt = useRef(0);

  function reset() {
    setSource(null); setImage(null); setPosition(''); setAlt(''); setCaption(''); setSaved(false); setStatus('');
  }
  useLayoutEffect(() => { reset(); return () => { generation.current++; imageAttempt.current++; }; }, [ast, chapter, allowed]);

  async function verifySource(file?: File) {
    const token = ++generation.current;
    imageAttempt.current++;
    const captured = captureStudioBuild(), current = () => token === generation.current && captured();
    reset();
    if (!file || busy) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > MAX_COMPOSITION_TXT_BYTES) throw new Error();
      const rows = compositionDraftRows(ast), raw = await file.arrayBuffer();
      if (!current()) return;
      if (!rows || !verifyCompositionOriginal(ast, rows, raw)) throw new Error();
      setSource({ name: file.name, rows, current });
    } catch { if (current()) setStatus('请选择与完整当前书稿一致的 UTF-8 原始 TXT。'); }
  }

  async function verifyPng(file?: File) {
    const token = ++imageAttempt.current;
    const current = () => token === imageAttempt.current && source?.current();
    setImage(null); setSaved(false); setStatus('');
    if (!file || !source?.current() || busy) return;
    try {
      if (!file.size || file.size > LESSON_PNG_MAX) throw new Error();
      const raw = await file.arrayBuffer();
      if (!current()) return;
      const result = await verifyLessonImage(file.name, raw);
      if (!current()) return;
      if (!result) throw new Error();
      setImage(result);
    } catch { if (current()) setStatus('无法核对所选 PNG；请检查文件名、静态 PNG 结构与尺寸限制。'); }
  }

  if (!allowed || !chapter) return null;
  const active = source?.current() ? source : null;
  const index = ast.chapters.indexOf(chapter);
  const preview = active && image && /^[1-9][0-9]{0,4}$/.test(position) ?
    buildLessonManifest(active.rows, index, Number(position) - 1, image, alt, caption) : null;

  function save() {
    if (!active?.current() || !preview || busy) return;
    const href = URL.createObjectURL(new Blob([JSON.stringify(preview, null, 2) + '\n'], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = href; link.download = 'illustrated-lesson.json';
    document.body.append(link);
    try { link.click(); setSaved(true); } finally { link.remove(); setTimeout(() => URL.revokeObjectURL(href), 1000); }
  }

  return <section aria-label="图解亲子共读清单">
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      generation.current++; imageAttempt.current++; reset(); setOpen(!open);
    }}>准备图解亲子共读清单</button>
    {open && <>
      <p>用于 Python 横排流式 EPUB，不是固定版。选定原文相邻两段和一张本地图片；不改稿、不复制图片，也不确认图片授权。</p>
      <label>完整原始 TXT <input type="file" accept=".txt,text/plain" disabled={busy} onChange={event => {
        void verifySource(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {active && index >= 0 && <>
        <p>当前章：{chapter.title}（清单章号 {index}）</p>
        <label>儿童阅读段序号（紧接一段作家长引导，最多 {Math.max(0, active.rows[index].length - 1)}）
          <input value={position} inputMode="numeric" maxLength={5} disabled={busy} onChange={event => {
            setPosition(event.currentTarget.value); setSaved(false);
          }} />
        </label>
        <label>原始 PNG（最多 8 MiB） <input type="file" accept=".png,image/png" disabled={busy} onChange={event => {
          void verifyPng(event.currentTarget.files?.[0]); event.currentTarget.value = '';
        }} /></label>
        <label>图片替代文字 <input value={alt} maxLength={1024} disabled={busy} onChange={event => {
          setAlt(event.currentTarget.value); setSaved(false);
        }} /></label>
        <label>图注 <input value={caption} maxLength={1024} disabled={busy} onChange={event => {
          setCaption(event.currentTarget.value); setSaved(false);
        }} /></label>
        {image && <p style={{ overflowWrap: 'anywhere' }}>已核对 PNG 文件结构及 SHA-256：{image.name} · {image.sha256}。未完整解码图片。</p>}
        {position && image && alt && caption && !preview && <p>原段须相邻、各自唯一，所有文字须为不超过 512 字符的有效单行。</p>}
        {preview && <section aria-label="亲子共读清单预览" style={{ overflowWrap: 'anywhere' }}>
          <dl><dt>儿童阅读</dt><dd>{preview.child}</dd><dt>家长引导</dt><dd>{preview.parent}</dd>
            <dt>替代文字</dt><dd>{preview.alt}</dd><dt>图注</dt><dd>{preview.caption}</dd></dl>
          <button type="button" disabled={busy} onClick={save}>保存图解亲子共读 JSON</button>
          {saved && <>
            <p>已请求保存清单。请将原始 PNG 与该清单相邻放置，Python 会再次核对原段和 PNG。</p>
            <StudioPythonPreviewHandoff sourceName={active.name} mode="illustrated-lesson" children={[preview.png]} />
          </>}
        </section>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

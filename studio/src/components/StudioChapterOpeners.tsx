import { useLayoutEffect, useRef, useState } from 'react';
import { compositionDraftRows, MAX_COMPOSITION_TXT_BYTES, verifyCompositionOriginal } from '../core/authoredCompositionManifest';
import { encodeChapterOpeners, type StudioOpener, type StudioOpenerImage } from '../core/studioChapterFigureManifest';
import { LESSON_PNG_MAX, verifyLessonImage } from '../core/studioIllustratedLesson';
import { useStudio } from '../state/store';
import type { BookAst } from '../types';
import { StudioPythonPreviewHandoff } from './StudioPythonPreviewHandoff';

export function StudioChapterOpeners({ ast }: { ast: BookAst }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const allowed = !dirty && importOrigin === 'desktop-local' && ast.source_kind === 'txt' && ast.chapters.length > 0 &&
    ast.chapters.every(ch => ch.blocks[0]?.kind === 'heading' && ch.blocks[0].text === ch.title);
  const [open, setOpen] = useState(false), [status, setStatus] = useState('');
  const [proof, setProof] = useState<{ name: string; current: () => boolean } | null>(null);
  const [chapter, setChapter] = useState(0), [image, setImage] = useState<StudioOpenerImage | null>(null);
  const [alt, setAlt] = useState(''), [caption, setCaption] = useState('');
  const [entries, setEntries] = useState<StudioOpener[]>([]), [saved, setSaved] = useState(false);
  const generation = useRef(0), imageToken = useRef(0);
  function clear() {
    setEntries([]); setSaved(false); setProof(null); setImage(null); setAlt(''); setCaption(''); setChapter(0); setStatus('');
  }
  useLayoutEffect(() => { clear(); return () => { generation.current++; imageToken.current++; }; }, [ast, allowed]);

  async function verifySource(file?: File) {
    const token = ++generation.current, captured = captureStudioBuild();
    const current = () => token === generation.current && captured();
    imageToken.current++; clear();
    if (!file || busy || !allowed) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > MAX_COMPOSITION_TXT_BYTES) throw new Error();
      const rows = compositionDraftRows(ast), raw = await file.arrayBuffer();
      if (!current()) return;
      if (!rows || !verifyCompositionOriginal(ast, rows, raw)) throw new Error();
      setProof({ name: file.name, current });
    } catch { if (current()) setStatus('完整原始 TXT 须与当前章标题及段落完全一致。'); }
  }
  async function loadImage(file?: File) {
    const token = ++imageToken.current;
    const current = () => token === imageToken.current && proof?.current();
    setImage(null); setSaved(false); setStatus('');
    if (!file || !current() || busy) return;
    try {
      if (!file.size || file.size > LESSON_PNG_MAX) throw new Error();
      const bytes = await file.arrayBuffer();
      if (!current()) return;
      const parsed = await verifyLessonImage(file.name, bytes);
      if (!current()) return;
      if (!parsed) throw new Error();
      setImage({ ...parsed, bytes: bytes.byteLength });
    } catch { if (current()) setStatus('不能核对所选静态 PNG，请检查文件名、大小及图片结构。'); }
  }
  if (!allowed) return null;
  const active = proof?.current() ? proof : null;
  const titles = ast.chapters.map(ch => ch.title);
  const candidate: StudioOpener | null = image && titles[chapter] ?
    { chapterIndex: chapter, chapterTitle: titles[chapter], image, alt, caption } : null;
  const canAdd = !!candidate && !!encodeChapterOpeners(titles, [...entries, candidate]);
  const manifest = active ? encodeChapterOpeners(titles, entries) : null;
  const pending = !!image || !!alt || !!caption;

  function save() {
    if (!active?.current() || !manifest || pending || busy) return;
    const href = URL.createObjectURL(new Blob([manifest.json], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = href; link.download = 'chapter-openers.json'; document.body.append(link);
    try { link.click(); setSaved(true); } finally { link.remove(); setTimeout(() => URL.revokeObjectURL(href), 1000); }
  }
  return <section aria-label="章首插图清单">
    <button type="button" className="abf-btn tiny" disabled={busy} aria-expanded={open} onClick={() => {
      generation.current++; imageToken.current++; clear(); setOpen(!open);
    }}>准备章首插图清单</button>
    {open && <>
      <p>给最多八章各加一张明确选定的章首图。清单不含图片字节、不确认授权，也不会启用同章图像叠放。</p>
      <label>完整原始 TXT <input type="file" accept=".txt,text/plain" disabled={busy} onChange={event => {
        void verifySource(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {active && <>
        <fieldset disabled={busy || entries.length >= 8}>
          <legend>新增章首图</legend>
          <label>最终章节 <select value={chapter} onChange={event => { setChapter(Number(event.currentTarget.value)); setSaved(false); }}>
            {ast.chapters.map((ch, i) => <option key={ch.id} value={i}>{i} · {ch.title}</option>)}
          </select></label>
          <label>原始 PNG <input type="file" accept=".png,image/png" onChange={event => {
            void loadImage(event.currentTarget.files?.[0]); event.currentTarget.value = '';
          }} /></label>
          {image && <p style={{ overflowWrap: 'anywhere' }}>{image.name} · SHA-256 {image.sha256}</p>}
          <label>替代文字 <input value={alt} maxLength={1024} onChange={event => { setAlt(event.currentTarget.value); setSaved(false); }} /></label>
          <label>图注（可附图源署名） <input value={caption} maxLength={1024} onChange={event => { setCaption(event.currentTarget.value); setSaved(false); }} /></label>
          <button type="button" disabled={!canAdd} onClick={() => {
            if (!active.current() || !candidate || !canAdd) return;
            setEntries([...entries, candidate]); setImage(null); setAlt(''); setCaption(''); setSaved(false);
          }}>确认这张章首图</button>
          {pending && <button type="button" onClick={() => {
            imageToken.current++; setImage(null); setAlt(''); setCaption(''); setStatus('');
          }}>清空未确认选择</button>}
          {image && alt && caption && !canAdd && <small>章节、图名、图像内容不可重复；替代文字与图注各限 512 字符，且需满足合计大小限制。</small>}
        </fieldset>
        {entries.length > 0 && <>
          <ol aria-label="待导出章首图" style={{ overflowWrap: 'anywhere' }}>{[...entries].sort((a,b) => a.chapterIndex-b.chapterIndex).map(item =>
            <li key={item.chapterIndex}>{item.chapterIndex} · {item.chapterTitle} · {item.image.name} · {item.caption}
              <button type="button" disabled={busy} onClick={() => {
                setEntries(entries.filter(entry => entry.chapterIndex !== item.chapterIndex)); setSaved(false);
              }}>移除该章插图</button>
            </li>)}</ol>
          <button type="button" disabled={!manifest || pending || busy} onClick={save}>保存章首图清单 JSON</button>
          {saved && manifest && <StudioPythonPreviewHandoff sourceName={active.name} mode="chapter-openers" children={manifest.filenames} />}
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

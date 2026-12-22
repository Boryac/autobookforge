import { useLayoutEffect, useRef, useState } from 'react';
import { compositionDraftRows, MAX_COMPOSITION_TXT_BYTES, verifyCompositionOriginal } from '../core/authoredCompositionManifest';
import { chapterFigureDigest, encodeAuthorFigureIndex, encodeChapterOpeners, type StudioOpener, type StudioOpenerImage } from '../core/studioChapterFigureManifest';
import { buildFigureCollectionPowerShell, FIGURE_COLLECTION_STYLES, type FigureCollectionStyle } from '../core/authoredPythonHandoff';
import { LESSON_PNG_MAX, verifyLessonImage } from '../core/studioIllustratedLesson';
import { useStudio } from '../state/store';
import type { BookAst } from '../types';

const labels: Record<FigureCollectionStyle, string> = {
  literary: '文艺（默认）', minimal: '简约', marginal: '侧题', stepmanual: '工序', registryfolio: '表册', versefolio: '诗笺',
  atlasfolio: '图鉴（候选）',
};

export function StudioChapterOpeners({ ast }: { ast: BookAst }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const allowed = !dirty && importOrigin === 'desktop-local' && ast.source_kind === 'txt' && ast.chapters.length > 0 &&
    ast.chapters.every(ch => ch.blocks[0]?.kind === 'heading' && ch.blocks[0].text === ch.title);
  const [open, setOpen] = useState(false), [status, setStatus] = useState('');
  const [proof, setProof] = useState<{ name: string; sha: string; rows: string[][]; current: () => boolean } | null>(null);
  const [chapter, setChapter] = useState(0), [image, setImage] = useState<StudioOpenerImage | null>(null);
  const [placement, setPlacement] = useState<'opener' | 'after'>('opener'), [anchor, setAnchor] = useState('');
  const [alt, setAlt] = useState(''), [caption, setCaption] = useState('');
  const [entries, setEntries] = useState<StudioOpener[]>([]), [indexChapters, setIndexChapters] = useState<number[]>([]);
  const [style, setStyle] = useState<FigureCollectionStyle>('literary');
  const [consent, setConsent] = useState(false), [command, setCommand] = useState('');
  const generation = useRef(0), imageToken = useRef(0), review = useRef(0);
  function resetApproval() { setConsent(false); setCommand(''); return ++review.current; }
  function clearImage() { setImage(null); setAlt(''); setCaption(''); setPlacement('opener'); setAnchor(''); }
  function clear() {
    resetApproval(); clearImage(); setEntries([]); setIndexChapters([]); setProof(null); setChapter(0); setStyle('literary'); setStatus('');
  }
  useLayoutEffect(() => { clear(); return () => { generation.current++; imageToken.current++; review.current++; }; }, [ast, allowed]);

  async function verifySource(file?: File) {
    const token = ++generation.current, captured = captureStudioBuild();
    const current = () => token === generation.current && captured();
    imageToken.current++; clear();
    if (!file || busy || !allowed) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > MAX_COMPOSITION_TXT_BYTES) throw new Error();
      const rows = compositionDraftRows(ast), raw = await file.arrayBuffer();
      if (!current()) return;
      if (raw.byteLength !== file.size || !rows || !verifyCompositionOriginal(ast, rows, raw)) throw new Error();
      const sha = await chapterFigureDigest(raw);
      if (current()) setProof({ name: file.name, sha, rows, current });
    } catch { if (current()) setStatus('原始 UTF-8 TXT 须与导入书稿的章标题及正文一致，且必须能核验字节摘要。'); }
  }
  async function loadImage(file?: File) {
    const token = ++imageToken.current;
    const current = () => token === imageToken.current && proof?.current();
    setImage(null); resetApproval(); setStatus('');
    if (!file || !current() || busy) return;
    try {
      if (!file.size || file.size > LESSON_PNG_MAX) throw new Error();
      const bytes = await file.arrayBuffer();
      if (!current()) return;
      const parsed = bytes.byteLength === file.size ? await verifyLessonImage(file.name, bytes) : null;
      if (!current()) return;
      if (!parsed) throw new Error();
      setImage({ ...parsed, bytes: bytes.byteLength });
    } catch { if (current()) setStatus('不能核对所选静态 PNG，请检查本地文件名、大小和图片结构。'); }
  }
  if (!allowed) return null;
  const active = proof?.current() ? proof : null;
  const titles = ast.chapters.map(ch => ch.title);
  const after = placement === 'after' && /^[1-9][0-9]{0,4}$/.test(anchor) ?
    active?.rows[chapter]?.[Number(anchor) - 1] : undefined;
  const candidate: StudioOpener | null = image && titles[chapter] && (placement === 'opener' || after !== undefined) ?
    { chapterIndex: chapter, chapterTitle: titles[chapter], image, alt, caption, afterParagraph: after } : null;
  const canAdd = !!candidate && !!encodeChapterOpeners(titles, [...entries, candidate], active?.rows);
  const manifest = active ? encodeChapterOpeners(titles, entries, active.rows) : null;
  const index = active && indexChapters.length ? encodeAuthorFigureIndex(titles, entries, indexChapters, active.rows) : null;
  const pending = !!image || !!alt || !!caption || placement === 'after';
  const eligible = !!manifest && (!indexChapters.length || !!index) && !pending && !busy;

  async function approve(checked: boolean) {
    const token = resetApproval();
    setStatus('');
    if (!checked || !eligible || !active || !manifest || !active.current()) return;
    setConsent(true);
    try {
      const encoder = new TextEncoder();
      const [collectionSha, indexSha] = await Promise.all([chapterFigureDigest(encoder.encode(manifest.json)),
        index ? chapterFigureDigest(encoder.encode(index)) : undefined]);
      const preview = buildFigureCollectionPowerShell(active.name, active.sha, collectionSha, entries.map(entry =>
        ({ name: entry.image.name, sha: entry.image.sha256 })), style, indexSha);
      if (token !== review.current || !active.current()) return;
      if (preview) setCommand(preview);
      else throw new Error();
    } catch {
      if (token === review.current && active.current()) { setConsent(false); setStatus('无法核对文件名或摘要，未生成命令。'); }
    }
  }
  function save(name: string, json: string) {
    if (!active?.current() || !eligible || !consent || !command) return;
    const href = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = href; link.download = name; document.body.append(link);
    try { link.click(); }
    finally { link.remove(); setTimeout(() => URL.revokeObjectURL(href), 1000); }
  }
  const sorted = [...entries].sort((a, b) => a.chapterIndex - b.chapterIndex);
  return <section aria-label="章首与段后插图清单">
    <button type="button" className="abf-btn tiny" disabled={busy} aria-expanded={open} onClick={() => {
      generation.current++; imageToken.current++; clear(); setOpen(!open);
    }}>准备插图清单与目录</button>
    {open && <>
      <p>每章最多明确选择一张本地 PNG，可放章首或唯一原段之后。摆放和图注不会自动生成；请自行核对图源及许可。</p>
      <label>核对原始 TXT <input type="file" accept=".txt,text/plain" disabled={busy} onChange={event => {
        void verifySource(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {active && <>
        <fieldset disabled={busy || entries.length >= 8}>
          <legend>新增插图</legend>
          <label>目标章节 <select name="figure-collection-chapter" value={chapter} onChange={event => {
            setChapter(Number(event.currentTarget.value)); setAnchor(''); resetApproval();
          }}>
            {ast.chapters.map((ch, i) => <option key={ch.id} value={i}>{i} · {ch.title}</option>)}
          </select></label>
          <label>插图位置 <select name="figure-collection-placement" value={placement} onChange={event => {
            setPlacement(event.currentTarget.value === 'after' ? 'after' : 'opener'); setAnchor(''); resetApproval();
          }}><option value="opener">章首</option><option value="after">原文段后</option></select></label>
          {placement === 'after' && <>
            <label>正文段号（从 1 开始，不含章标题）<input name="figure-collection-anchor" inputMode="numeric"
              value={anchor} maxLength={5} onChange={event => { setAnchor(event.currentTarget.value); resetApproval(); }} /></label>
            {after && <p style={{ overflowWrap: 'anywhere' }}>{after.slice(0, 512)}{after.length > 512 ? '…' : ''}</p>}
          </>}
          <label>原始 PNG <input name="figure-collection-image" type="file" accept=".png,image/png" onChange={event => {
            void loadImage(event.currentTarget.files?.[0]); event.currentTarget.value = '';
          }} /></label>
          {image && <p style={{ overflowWrap: 'anywhere' }}>{image.name} · SHA-256 {image.sha256}</p>}
          <label>替代文字 <input name="figure-collection-alt" value={alt} maxLength={1024} onChange={event => {
            setAlt(event.currentTarget.value); resetApproval();
          }} /></label>
          <label>图注（可附图源与许可）<input name="figure-collection-caption" value={caption} maxLength={1024} onChange={event => {
            setCaption(event.currentTarget.value); resetApproval();
          }} /></label>
          <button type="button" disabled={!canAdd} onClick={() => {
            if (!active.current() || !candidate || !canAdd) return;
            setEntries([...entries, candidate]); clearImage(); resetApproval();
          }}>确认加入选图</button>
          {pending && <button type="button" onClick={() => {
            imageToken.current++; clearImage(); resetApproval(); setStatus('');
          }}>清除未确认选择</button>}
          {image && alt && caption && !canAdd && <small>章节、图名和图像字节须分别唯一；段后锚点须对应唯一原文，替代文字及图注各限 512 字符。图片另有大小与像素限制。</small>}
        </fieldset>
        {!!entries.length && <>
          <ol aria-label="插图已选清单" style={{ overflowWrap: 'anywhere' }}>{sorted.map(item =>
            <li key={item.chapterIndex}>{item.chapterIndex} · {item.chapterTitle} · {item.image.name} · {item.caption} · {item.afterParagraph === undefined ? '章首' : '段后'}
              <button type="button" disabled={busy} onClick={() => {
                setEntries(entries.filter(entry => entry.chapterIndex !== item.chapterIndex));
                setIndexChapters(indexChapters.filter(ch => ch !== item.chapterIndex)); resetApproval();
              }}>移除此图</button>
            </li>)}</ol>
          {entries.length >= 2 && <fieldset disabled={busy}>
            <legend>插图目录（可选，仅收录手选图片，按原稿章序）</legend>
            {sorted.map(item => <label key={item.chapterIndex}><input type="checkbox" name={'figure-index-' + item.chapterIndex}
              checked={indexChapters.includes(item.chapterIndex)} onChange={event => {
                const next = event.currentTarget.checked; resetApproval();
                setIndexChapters(previous => next ? [...previous, item.chapterIndex] : previous.filter(ch => ch !== item.chapterIndex));
              }} /> {item.chapterTitle} · {item.caption}</label>)}
          </fieldset>}
          <label>插图预览样式 <select name="figure-collection-style" value={style} disabled={busy} onChange={event => {
            const next = FIGURE_COLLECTION_STYLES.find(key => key === event.currentTarget.value);
            if (next) { setStyle(next); resetApproval(); }
          }}>{FIGURE_COLLECTION_STYLES.map(key => <option key={key} value={key}>{labels[key]}</option>)}</select></label>
          {eligible && <label><input name="figure-collection-consent" type="checkbox" checked={consent}
            onChange={event => { void approve(event.currentTarget.checked); }} /> 我已核对原稿定位、所选 PNG、图注、目录范围和样式</label>}
          {eligible && command && <>
            <p>把原稿、所有原始 PNG 和下载的清单放在同一目录。手动命令会检查每份文件的摘要，在新目录生成预览，不修改原稿、不发布。</p>
            <button type="button" onClick={() => save('chapter-openers.json', manifest!.json)}>下载插图清单 JSON</button>
            {index && <button type="button" onClick={() => save('figure-index.json', index)}>下载插图目录 JSON</button>}
            <label>PowerShell 预览命令 <textarea name="figure-collection-command" readOnly value={command} rows={6}
              onFocus={event => event.currentTarget.select()} /></label>
          </>}
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

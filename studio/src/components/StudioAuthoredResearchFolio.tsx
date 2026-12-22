import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import type { BookAst } from '../types';
import { compositionDraftRows, MAX_COMPOSITION_TXT_BYTES, verifyCompositionOriginal } from '../core/authoredCompositionManifest';
import { codeExampleDigest } from '../core/authoredCodeExampleManifest';
import { buildResearchFolioPowerShell } from '../core/authoredPythonHandoff';
import { encodeResearchFolio, researchArticle, RESEARCH_FOLIO_STYLES,
  type ResearchFolioChoice, type ResearchFolioStyle } from '../core/authoredResearchFolioManifest';

type Source = { name: string; sha: string; chapters: string[][]; rawRows: string[]; current: () => boolean };
export function StudioAuthoredResearchFolio({ ast }: { ast: BookAst }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const allowed = !dirty && importOrigin === 'desktop-local' && ast.source_kind === 'txt' && ast.chapters.length > 0 &&
    ast.chapters.every(chapter => chapter.blocks[0]?.kind === 'heading' && chapter.blocks[0].text === chapter.title);
  const [open, setOpen] = useState(false), [source, setSource] = useState<Source | null>(null), [status, setStatus] = useState('');
  const [chapter, setChapter] = useState(''), [keywords, setKeywords] = useState(false);
  const [selected, setSelected] = useState<ResearchFolioChoice[]>([]), [style, setStyle] = useState<ResearchFolioStyle>('literary');
  const [approved, setApproved] = useState(false), [command, setCommand] = useState('');
  const sourceToken = useRef(0), reviewToken = useRef(0);
  function reset() { setApproved(false); setCommand(''); setStatus(''); return ++reviewToken.current; }
  function clear() { setSource(null); setSelected([]); setChapter(''); setKeywords(false); setStyle('literary'); reset(); }
  useLayoutEffect(() => { clear(); return () => { sourceToken.current++; reviewToken.current++; }; }, [ast, allowed]);
  const active = source?.current() ? source : null;
  const titles = useMemo(() => ast.chapters.map(item => item.title), [ast]);
  const index = Number(chapter);
  const draft = active && chapter !== '' && active.chapters[index] ?
    researchArticle(active.chapters[index], titles[index], index, keywords) : null;
  const preview = useMemo(() => active ? encodeResearchFolio(titles, active.chapters, active.rawRows, selected) : null, [active,titles,selected]);
  const choices = useMemo(() => active && draft && !selected.some(item => item.chapterIndex === index) ?
    [...selected, { chapterIndex: index, includeKeywords: keywords }] : null, [active, !!draft, index, keywords, selected]);
  const canAdd = useMemo(() => !!(active && choices && encodeResearchFolio(titles, active.chapters, active.rawRows, choices)),
    [active,titles,choices]);

  async function read(file?: File) {
    const token = ++sourceToken.current, capture = captureStudioBuild();
    const current = () => token === sourceToken.current && capture();
    clear();
    if (!file || busy || !open || !allowed) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > MAX_COMPOSITION_TXT_BYTES) throw new Error();
      const chapters = compositionDraftRows(ast), raw = await file.arrayBuffer();
      if (!current()) return;
      if (!chapters || raw.byteLength !== file.size || !verifyCompositionOriginal(ast, chapters, raw)) throw new Error();
      const rawRows = new TextDecoder('utf-8', { fatal: true }).decode(raw).split(/\r\n|\r|\n/);
      const sha = await codeExampleDigest(raw);
      if (current()) setSource({ current, chapters, rawRows, name: file.name, sha });
    } catch { if (current()) setStatus('未核对原稿，请选与已导入各章逐行一致的 UTF-8 TXT。'); }
  }
  async function confirm(next: boolean) {
    const token = reset();
    if (!next || !active?.current() || !preview || chapter !== '' || busy) return;
    setApproved(true);
    try {
      const sha = await codeExampleDigest(new TextEncoder().encode(preview.json));
      const result = buildResearchFolioPowerShell(active.name, active.sha, sha, style);
      if (token !== reviewToken.current || !active.current()) return;
      if (result) setCommand(result);
      else throw new Error();
    } catch {
      if (token === reviewToken.current && active.current()) {
        setApproved(false); setStatus('无法核对文件名或摘要，未生成命令。');
      }
    }
  }
  function save() {
    if (!preview || !approved || !command || busy || !active?.current() || chapter !== '') return;
    const url = URL.createObjectURL(new Blob([preview.json], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = url; link.download = 'papers.json'; document.body.append(link);
    try { link.click(); } finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
  }

  if (!allowed) return null;
  return <section aria-label="论文页清单" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      sourceToken.current++; clear(); setOpen(!open);
    }}>准备论文页清单</button>
    {open && <>
      <p>选择最多八个原稿章节。论文题名、署名和摘要必须是本章前三行非空正文，且题名不得等于外层章题。只有明确勾选时，第四行才作为原有关键词；之后必须还有正文。</p>
      <label>核对完整原始 TXT <input name="research-folio-source" type="file" accept=".txt,text/plain" disabled={busy} onChange={event => {
        void read(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {active && <>
        <fieldset disabled={busy || selected.length >= 8}>
          <legend>选择论文原文</legend>
          <label>来源章节 <select name="research-folio-chapter" value={chapter} onChange={event => {
            reset(); setKeywords(false); setChapter(event.currentTarget.value);
          }}><option value="">请选择章节</option>
            {ast.chapters.map((item, i) => <option key={item.id} value={i} disabled={selected.some(row => row.chapterIndex === i)}>
              {i} · {item.title}</option>)}
          </select></label>
          {chapter !== '' && <>
            <label><input name="research-folio-keywords" type="checkbox" checked={keywords} onChange={event => {
              reset(); setKeywords(event.currentTarget.checked);
            }} /> 第四行是作者已写的关键词</label>
            {draft && <dl><dt>论文题名</dt><dd>{draft.heading}</dd><dt>署名</dt><dd>{draft.byline}</dd>
              <dt>摘要</dt><dd>{draft.abstract}</dd>{draft.keywords !== undefined && <><dt>关键词</dt><dd>{draft.keywords}</dd></>}</dl>}
            {!canAdd && <p role="status">所选原文缺字段、无后续正文、超限、位于代码围栏内、重复或与其他所选原文重叠。</p>}
            <button type="button" disabled={!canAdd} onClick={() => {
              if (!active.current() || !choices || !canAdd) return;
              setSelected(choices); setChapter(''); setKeywords(false); reset();
            }}>确认加入此篇</button>
            <button type="button" onClick={() => { setChapter(''); setKeywords(false); reset(); }}>取消当前选择</button>
          </>}
        </fieldset>
        {preview && <>
          <ol aria-label="论文原文已选清单">{preview.articles.map(item => <li key={item.chapter_index}>
            <strong>{item.heading}</strong> · {titles[item.chapter_index]} · {item.byline}
            {item.keywords !== undefined && <> · 含原文关键词</>}
            <button type="button" disabled={busy} onClick={() => {
              setSelected(selected.filter(row => row.chapterIndex !== item.chapter_index)); reset();
            }}>移除此篇</button>
          </li>)}</ol>
          <label>论文预览样式 <select name="research-folio-style" value={style} disabled={busy} onChange={event => {
            const next = RESEARCH_FOLIO_STYLES.find(value => value === event.currentTarget.value);
            if (next) { setStyle(next); reset(); }
          }}><option value="literary">文艺（对照）</option><option value="researchfolio">论文页（候选）</option></select></label>
          {chapter === '' && !busy && <label><input name="research-folio-consent" type="checkbox" checked={approved}
            onChange={event => { void confirm(event.currentTarget.checked); }} /> 我已核对选定章、论文原文与样式</label>}
          {chapter === '' && !busy && command && <>
            <p>将下载的 papers.json 与原始 TXT 放在同一文件夹并保留原字节，从该目录手动运行。Studio 不补写署名或摘要、不修改全书作者、不运行命令或发布。</p>
            <button type="button" onClick={save}>下载论文页 JSON</button>
            <label>PowerShell 预览命令 <textarea name="research-folio-command" readOnly rows={6} value={command}
              onFocus={event => event.currentTarget.select()} /></label>
          </>}
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

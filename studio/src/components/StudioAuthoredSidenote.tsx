import { useId, useLayoutEffect, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import type { BookAst, ChapterDto } from '../types';
import { MAX_SIDENOTE_TXT_BYTES, prepareSidenoteManifest, verifySidenoteTxt } from '../core/authoredSidenoteManifest';

import { MAX_LETTER_MANIFEST_BYTES, type StudioLetterManifest } from '../core/authoredLetterManifest';
import { MAX_CHAT_MANIFEST_BYTES, type StudioChatManifest } from '../core/authoredChatManifest';
import { MAX_SELF_CHECK_MANIFEST_BYTES, type StudioSelfCheckManifest } from '../core/authoredSelfCheckManifest';
import { MAX_TIMELINE_MANIFEST_BYTES, type StudioTimelineManifest } from '../core/authoredTimelineManifest';
import { MAX_INTERVIEW_MANIFEST_BYTES, type StudioInterviewManifest } from '../core/authoredInterviewManifest';
import { MAX_PROCEDURE_MANIFEST_BYTES, type StudioProcedureManifest } from '../core/authoredProcedureManifest';
import { MAX_REFERENCE_TABLE_MANIFEST_BYTES, type StudioReferenceTableManifest } from '../core/authoredReferenceTableManifest';
import { MAX_VERSE_MANIFEST_BYTES, type StudioVerseManifest } from '../core/authoredVerseManifest';
import { MAX_EPIGRAPH_MANIFEST_BYTES, type StudioEpigraphManifest } from '../core/authoredEpigraphManifest';
import { StudioAuthoredEpigraph } from './StudioAuthoredEpigraph';
import { StudioAuthoredVerse } from './StudioAuthoredVerse';
import { StudioAuthoredReferenceTable } from './StudioAuthoredReferenceTable';
import { StudioAuthoredProcedure } from './StudioAuthoredProcedure';
import { StudioAuthoredInterview } from './StudioAuthoredInterview';
import { StudioAuthoredTimeline } from './StudioAuthoredTimeline';
import { StudioAuthoredSelfCheck } from './StudioAuthoredSelfCheck';
import { StudioAuthoredChat } from './StudioAuthoredChat';
import { StudioAuthoredLetter } from './StudioAuthoredLetter';

const modes = {
  sidenote: { label: '旁注', max: 16 * 1024 },
  letter: { label: '书信', max: MAX_LETTER_MANIFEST_BYTES },
  chat: { label: '对话气泡', max: MAX_CHAT_MANIFEST_BYTES },
  'self-check': { label: '自查题', max: MAX_SELF_CHECK_MANIFEST_BYTES },
  timeline: { label: '时间线', max: MAX_TIMELINE_MANIFEST_BYTES },
  interview: { label: '访谈', max: MAX_INTERVIEW_MANIFEST_BYTES },
  procedure: { label: '技术流程', max: MAX_PROCEDURE_MANIFEST_BYTES },
  'reference-table': { label: '双列参考表', max: MAX_REFERENCE_TABLE_MANIFEST_BYTES },
  verse: { label: '诗节', max: MAX_VERSE_MANIFEST_BYTES },
  epigraph: { label: '章前引语', max: MAX_EPIGRAPH_MANIFEST_BYTES },
} as const;
type Mode = keyof typeof modes;
type Evidence = { current: () => boolean; lines: string[] };

export function StudioAuthoredSidenote({ source, chapter }: { source: BookAst; chapter?: ChapterDto }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const generation = useRef(0);
  const group = useId();
  const [mode, setMode] = useState<Mode>('sidenote');
  const [open, setOpen] = useState(false);
  const [evidence, setEvidence] = useState<Evidence | null>(null);
  const [selection, setSelection] = useState('');
  const [status, setStatus] = useState('');
  const allowed = !dirty && importOrigin === 'desktop-local' && source.source_kind === 'txt' &&
    source.chapters.length === 1 && chapter === source.chapters[0];
  useLayoutEffect(() => {
    setEvidence(null); setSelection(''); setStatus('');
    return () => { generation.current++; };
  }, [source, chapter, allowed]);
  if (!allowed || !chapter) return null;
  const active = open && evidence?.current() ? evidence : null;
  const preview = mode === 'sidenote' && active && selection !== '' ? prepareSidenoteManifest(active.lines, Number(selection)) : null;

  async function read(file: File | undefined, currentChapter: ChapterDto) {
    const token = ++generation.current;
    const capture = captureStudioBuild();
    const current = () => token === generation.current && capture();
    setEvidence(null); setSelection(''); setStatus('');
    if (!file || busy || !open) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || file.size > MAX_SIDENOTE_TXT_BYTES) throw new Error();
      const bytes = await file.arrayBuffer();
      if (!current()) return;
      if (bytes.byteLength > MAX_SIDENOTE_TXT_BYTES) throw new Error();
      const lines = verifySidenoteTxt(source, currentChapter, new TextDecoder('utf-8', { fatal: true }).decode(bytes));
      if (!lines) throw new Error();
      if (current()) setEvidence({ current, lines });
    } catch {
      if (current()) setStatus('TXT 必须为 UTF-8、单章纯段落，且全部非空行与此稿一致。未生成清单。');
    }
  }

  function download(manifest: NonNullable<typeof preview> | StudioLetterManifest | StudioChatManifest | StudioSelfCheckManifest | StudioTimelineManifest | StudioInterviewManifest | StudioProcedureManifest | StudioReferenceTableManifest | StudioVerseManifest | StudioEpigraphManifest) {
    if (busy || !active?.current()) return;
    const kind = 'quote' in manifest ? 'epigraph' : 'stanzas' in manifest ? 'verse' : 'header' in manifest ? 'reference-table' : 'steps' in manifest ? 'procedure' : 'exchanges' in manifest ? 'interview' : 'events' in manifest ? 'timeline' : 'question' in manifest ? 'self-check' : 'turns' in manifest ? 'chat' : 'paragraphs' in manifest ? 'letter' : 'sidenote';
    if (kind !== mode) return;
    const bytes = new TextEncoder().encode(JSON.stringify(manifest, null, 2) + '\n');
    if (bytes.byteLength > modes[kind].max) return;
    const url = URL.createObjectURL(new Blob([bytes], { type: 'application/json' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = kind + '.json';
    document.body.append(link);
    try { link.click(); } finally {
      link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000);
    }
    setStatus('已请求本地下载' + modes[kind].label + '清单；未修改稿件或生成 EPUB。');
  }

  return <section aria-label="作者旁注清单">
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      ++generation.current; setOpen(!open); setMode('sidenote'); setEvidence(null); setSelection(''); setStatus('');
    }}>制作作者旁注清单</button>
    {open && <>
      <p>仅辅助 Python CLI 横排 EPUB；Studio 不会据此渲染、导出或修改稿件。可选旁注、书信、对话气泡、自查题、时间线、访谈、技术流程、双列参考表、诗节或章前引语，清单包含原文，不要公开分享。</p>
      <fieldset disabled={busy}>
        <legend>清单类型</legend>
        {(Object.keys(modes) as Mode[]).map(choice => <label key={choice}>
          <input type="radio" name={group} value={choice} checked={mode === choice} onChange={() => {
            setMode(choice); setSelection(''); setStatus('');
          }} />{modes[choice].label}
        </label>)}
      </fieldset>
      <label>核对原始单章 TXT <input type="file" accept=".txt,text/plain" disabled={busy}
        onChange={event => { void read(event.currentTarget.files?.[0], chapter); event.currentTarget.value = ''; }} /></label>
      {active && mode === 'sidenote' && <label>选择正文及紧随的旁注 <select value={selection} disabled={busy} onChange={event => {
        if (active.current()) { setSelection(event.currentTarget.value); setStatus(''); }
      }}>
        <option value="">请选择两行</option>
        {active.lines.slice(0,-1).map((line, index) =>
          <option key={index} value={index}>第 {index + 1}–{index + 2} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
      </select></label>}
      {active && mode === 'sidenote' && selection && !preview && <p role="status">两行有重复、超限或不是唯一相邻组合，不能生成清单。</p>}
      {preview && <section aria-label="旁注清单预览" style={{ overflowWrap: 'anywhere' }}>
        <dl><dt>Python 清单章号（从 0 开始）</dt><dd>{preview.chapter_index}</dd>
          <dt>原文段落</dt><dd style={{ whiteSpace: 'pre-wrap' }}>{preview.paragraph}</dd>
          <dt>原文旁注</dt><dd style={{ whiteSpace: 'pre-wrap' }}>{preview.note}</dd></dl>
        <p>CLI 会以清洗和分章后的实际稿件重新核对；此预览不代表通过 EPUB 校验。</p>
        <button type="button" disabled={busy} onClick={() => download(preview)}>下载旁注清单 JSON</button>
      </section>}
      {active && mode === 'letter' && <StudioAuthoredLetter lines={active.lines} current={active.current} busy={busy} save={download} />}
      {active && mode === 'chat' && <StudioAuthoredChat lines={active.lines} current={active.current} busy={busy} save={download} />}
      {active && mode === 'self-check' && <StudioAuthoredSelfCheck lines={active.lines} current={active.current} busy={busy} save={download} />}
      {active && mode === 'timeline' && <StudioAuthoredTimeline lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download} />}
      {active && mode === 'interview' && <StudioAuthoredInterview lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download} />}
      {active && mode === 'procedure' && <StudioAuthoredProcedure lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download} />}
      {active && mode === 'reference-table' && <StudioAuthoredReferenceTable lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download} />}
      {active && mode === 'verse' && <StudioAuthoredVerse lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download} />}
      {active && mode === 'epigraph' && <StudioAuthoredEpigraph lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download} />}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

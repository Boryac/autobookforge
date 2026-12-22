import { useId, useLayoutEffect, useRef, useState } from 'react';
import { StudioPythonPreviewHandoff } from './StudioPythonPreviewHandoff';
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
import { MAX_SYSTEM_PANEL_BYTES, type StudioSystemPanelManifest } from '../core/authoredSystemPanelManifest';
import { compositionDraftRows, MAX_COMPOSITION_TXT_BYTES, verifyCompositionOriginal } from '../core/authoredCompositionManifest';
import { StudioAuthoredSystemPanel } from './StudioAuthoredSystemPanel';
import { StudioAuthoredEpigraph } from './StudioAuthoredEpigraph';
import { StudioAnnotatedVerse } from './StudioAnnotatedVerse';
import { StudioInlineFigure } from './StudioInlineFigure';
import { StudioParallelText } from './StudioParallelText';
import { StudioDramaticScript } from './StudioDramaticScript';
import { StudioAuthoredVerse } from './StudioAuthoredVerse';
import { StudioAuthoredReferenceTable } from './StudioAuthoredReferenceTable';
import { StudioAuthoredProcedure } from './StudioAuthoredProcedure';
import { StudioAuthoredAnnal } from './StudioAuthoredAnnal';
import { MAX_ANNAL_MANIFEST_BYTES, type StudioAnnalManifest } from '../core/authoredAnnalManifest';
import { StudioAuthoredInterview } from './StudioAuthoredInterview';
import { StudioAuthoredTimeline } from './StudioAuthoredTimeline';
import { StudioAuthoredSelfCheck } from './StudioAuthoredSelfCheck';
import { StudioAuthoredWitness } from './StudioAuthoredWitness';
import { MAX_WITNESS_MANIFEST_BYTES, type StudioWitnessManifest } from '../core/authoredWitnessManifest';
import { StudioAuthoredChat } from './StudioAuthoredChat';
import { StudioAuthoredLetter } from './StudioAuthoredLetter';

const modes = {
  sidenote: { label: '旁注', max: 16 * 1024 },
  letter: { label: '书信', max: MAX_LETTER_MANIFEST_BYTES },
  chat: { label: '对话气泡', max: MAX_CHAT_MANIFEST_BYTES },
  'self-check': { label: '自查题', max: MAX_SELF_CHECK_MANIFEST_BYTES },
  witness: { label: '异文校勘', max: MAX_WITNESS_MANIFEST_BYTES },
  timeline: { label: '时间线', max: MAX_TIMELINE_MANIFEST_BYTES },
  'annal-record': { label: '纪事条目', max: MAX_ANNAL_MANIFEST_BYTES },
  interview: { label: '访谈', max: MAX_INTERVIEW_MANIFEST_BYTES },
  procedure: { label: '技术流程', max: MAX_PROCEDURE_MANIFEST_BYTES },
  'reference-table': { label: '双列参考表', max: MAX_REFERENCE_TABLE_MANIFEST_BYTES },
  'inline-figure': { label: '段后插图', max: 16 * 1024 },
  'parallel-text': { label: '双语对照', max: 16 * 1024 },
  'dramatic-script': { label: '剧本场记', max: 16 * 1024 },
  verse: { label: '诗节', max: MAX_VERSE_MANIFEST_BYTES },
  epigraph: { label: '章前引语', max: MAX_EPIGRAPH_MANIFEST_BYTES },
  'system-panel': { label: '系统面板', max: MAX_SYSTEM_PANEL_BYTES },
} as const;
type Mode = keyof typeof modes;
type Evidence = { current: () => boolean; lines: string[]; sourceName: string; sourceSha?: string;
  system?: { original: string[]; index: number }; literalRows?: string[] };

async function verifySourceDigest(bytes: ArrayBuffer) {
  try {
    if (globalThis.crypto?.subtle) {
      const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
      return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
    }
  } catch { /* Unpinned individual manifest workflows remain available. */ }
  return undefined;
}

export function StudioAuthoredSidenote({ source, chapter }: { source: BookAst; chapter?: ChapterDto }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const generation = useRef(0);
  const group = useId();
  const [mode, setMode] = useState<Mode>('sidenote');
  const [open, setOpen] = useState(false);
  const [evidence, setEvidence] = useState<Evidence | null>(null);
  const [selection, setSelection] = useState('');
  const [handedOff, setHandedOff] = useState<Mode | null>(null);
  const [status, setStatus] = useState('');
  const nativeTxt = !dirty && importOrigin === 'desktop-local' && source.source_kind === 'txt';
  const single = nativeTxt && source.chapters.length === 1 && chapter === source.chapters[0];
  const system = nativeTxt && !!chapter && chapter.blocks[0]?.kind === 'heading' &&
    chapter.blocks[0].text === chapter.title && source.chapters.includes(chapter);
  const multiChapter = system && source.chapters.length > 1 && source.chapters.every(item =>
    item.blocks[0]?.kind === 'heading' && item.blocks[0].text === item.title);
  const allowed = single || system;
  const activeMode = single ? mode : (mode === 'timeline' || mode === 'interview' || mode === 'annal-record' || mode === 'dramatic-script' || mode === 'parallel-text' || mode === 'inline-figure' || mode === 'procedure' || mode === 'letter' || mode === 'self-check' || mode === 'witness') && multiChapter ? mode : 'system-panel';
  useLayoutEffect(() => {
    setEvidence(null); setSelection(''); setHandedOff(null); setStatus('');
    return () => { generation.current++; };
  }, [source, chapter, allowed, single, system, multiChapter]);
  if (!allowed || !chapter) return null;
  const fullScope = (next: Mode) => next === 'system-panel' || ((next === 'annal-record' || next === 'dramatic-script' || next === 'parallel-text' || next === 'inline-figure' || next === 'procedure' || next === 'letter' || next === 'self-check' || next === 'witness') && system) || !single;
  const active = open && evidence?.current() ? evidence : null;
  const preview = activeMode === 'sidenote' && active && selection !== '' ? prepareSidenoteManifest(active.lines, Number(selection)) : null;

  async function read(file: File | undefined, currentChapter: ChapterDto) {
    const token = ++generation.current;
    const capture = captureStudioBuild();
    const current = () => token === generation.current && capture();
    setEvidence(null); setSelection(''); setHandedOff(null); setStatus('');
    if (!file || busy || !open) return;
    const systemMode = activeMode === 'system-panel';
    const wholeBookMode = fullScope(activeMode);
    const cap = wholeBookMode ? MAX_COMPOSITION_TXT_BYTES : MAX_SIDENOTE_TXT_BYTES;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || file.size > cap) throw new Error();
      const bytes = await file.arrayBuffer();
      if (!current()) return;
      if (bytes.byteLength > cap) throw new Error();
      const witness = activeMode === 'witness';
      const literalRows = witness || activeMode === 'inline-figure' ? new TextDecoder('utf-8', { fatal: true }).decode(bytes).split(/\r\n|\r|\n/) : undefined;
      if (wholeBookMode) {
        const index = source.chapters.indexOf(currentChapter);
        const chapters = system ? compositionDraftRows(source) : null;
        const original = chapters && verifyCompositionOriginal(source, chapters, bytes);
        if (index < 0 || !chapters || !original || (!systemMode && chapters[index].length > 500)) throw new Error();
        const sourceSha = await verifySourceDigest(bytes);
        if (witness && !sourceSha) throw new Error();
        if (current()) setEvidence({ current, lines: chapters[index], sourceName: file.name, sourceSha, system: { original, index }, literalRows });
      } else {
        const lines = verifySidenoteTxt(source, currentChapter, new TextDecoder('utf-8', { fatal: true }).decode(bytes));
        if (!lines) throw new Error();
        const sourceSha = await verifySourceDigest(bytes);
        if (witness && !sourceSha) throw new Error();
        if (current()) setEvidence({ current, lines, sourceName: file.name, sourceSha, literalRows });
      }
    } catch {
      if (current()) setStatus(wholeBookMode && !systemMode ? '请选择完整 UTF-8 原稿，章标题及原段必须与当前书稿一致，所选章最多 500 个非空段。未生成' + modes[activeMode].label + '清单。' : systemMode ? '完整 UTF-8 原稿必须与已导入章题和非空行逐一一致。未生成面板清单。' :
        'TXT 必须为 UTF-8、单章纯段落，且全部非空行与此稿一致。未生成清单。');
    }
  }

  function download(manifest: NonNullable<typeof preview> | StudioLetterManifest | StudioChatManifest | StudioSelfCheckManifest | StudioTimelineManifest | StudioInterviewManifest | StudioProcedureManifest | StudioReferenceTableManifest | StudioVerseManifest | StudioEpigraphManifest | StudioSystemPanelManifest | StudioAnnalManifest | StudioWitnessManifest) {
    if (busy || !active?.current()) return;
    const kind = 'witnesses' in manifest ? 'witness' : 'editorial_note' in manifest ? 'annal-record' : 'chapter_title' in manifest ? 'system-panel' : 'quote' in manifest ? 'epigraph' : 'stanzas' in manifest ? 'verse' : 'header' in manifest ? 'reference-table' : 'steps' in manifest ? 'procedure' : 'exchanges' in manifest ? 'interview' : 'events' in manifest ? 'timeline' : 'question' in manifest ? 'self-check' : 'turns' in manifest ? 'chat' : 'paragraphs' in manifest ? 'letter' : 'sidenote';
    if (kind !== activeMode) return;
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
    setHandedOff(kind);
    setStatus('已请求本地下载' + modes[kind].label + '清单；未修改稿件或生成 EPUB。');
  }

  return <section aria-label="作者旁注清单">
    <button type="button" className="abf-btn tiny" aria-expanded={open && (single || activeMode === 'system-panel')} disabled={busy} onClick={() => {
      ++generation.current; setOpen(!open || (!single && activeMode !== 'system-panel')); setMode(single ? 'sidenote' : 'system-panel'); setEvidence(null); setSelection(''); setHandedOff(null); setStatus('');
    }}>{single ? '制作作者旁注清单' : '制作系统面板清单'}</button>
    {multiChapter && (['timeline', 'interview', 'annal-record', 'dramatic-script', 'parallel-text', 'inline-figure', 'procedure', 'letter', 'self-check', 'witness'] as const).map(next => <button key={next} type="button" className="abf-btn tiny"
      disabled={busy} aria-expanded={open && activeMode === next} onClick={() => {
        ++generation.current; setOpen(!open || activeMode !== next); setMode(next); setEvidence(null);
        setSelection(''); setHandedOff(null); setStatus('');
      }}>制作{modes[next].label}清单</button>)}
    {open && <>
      <p>仅辅助 Python CLI 横排 EPUB；Studio 不会据此渲染、导出或修改稿件。{single ? '从下方选择清单类型。' : '多章稿件的此入口只制作当前章的清单。'}清单包含原文，不要公开分享。</p>
      {single && <fieldset disabled={busy}>
        <legend>清单类型</legend>
        {(Object.keys(modes) as Mode[]).filter(choice => choice !== 'system-panel' || system).map(choice => <label key={choice}>
          <input type="radio" name={group} value={choice} checked={mode === choice} onChange={() => {
            if (choice !== mode && (fullScope(choice) !== fullScope(mode) || choice === 'witness' || mode === 'witness' || choice === 'inline-figure' || mode === 'inline-figure')) {
              generation.current++; setEvidence(null);
            }
            setMode(choice); setSelection(''); setHandedOff(null); setStatus('');
          }} />{modes[choice].label}
        </label>)}
      </fieldset>}
      <label>{fullScope(activeMode) ? '核对完整原始 TXT' : '核对原始单章 TXT'} <input type="file" accept=".txt,text/plain" disabled={busy}
        onChange={event => { void read(event.currentTarget.files?.[0], chapter); event.currentTarget.value = ''; }} /></label>
      {active && activeMode === 'sidenote' && <label>选择正文及紧随的旁注 <select value={selection} disabled={busy} onChange={event => {
        if (active.current()) { setSelection(event.currentTarget.value); setStatus(''); }
      }}>
        <option value="">请选择两行</option>
        {active.lines.slice(0,-1).map((line, index) =>
          <option key={index} value={index}>第 {index + 1}–{index + 2} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
      </select></label>}
      {active && activeMode === 'sidenote' && selection && !preview && <p role="status">两行有重复、超限或不是唯一相邻组合，不能生成清单。</p>}
      {preview && <section aria-label="旁注清单预览" style={{ overflowWrap: 'anywhere' }}>
        <dl><dt>Python 清单章号（从 0 开始）</dt><dd>{preview.chapter_index}</dd>
          <dt>原文段落</dt><dd style={{ whiteSpace: 'pre-wrap' }}>{preview.paragraph}</dd>
          <dt>原文旁注</dt><dd style={{ whiteSpace: 'pre-wrap' }}>{preview.note}</dd></dl>
        <p>CLI 会以清洗和分章后的实际稿件重新核对；此预览不代表通过 EPUB 校验。</p>
        <button type="button" disabled={busy} onClick={() => download(preview)}>下载旁注清单 JSON</button>
      </section>}
      {active && activeMode === 'letter' && <StudioAuthoredLetter lines={active.lines} current={active.current} busy={busy} chapterIndex={active.system?.index}
        sourceName={active.sourceName} sourceSha={active.sourceSha} save={download} />}
      {active && activeMode === 'chat' && <StudioAuthoredChat lines={active.lines} current={active.current} busy={busy} save={download} />}
      {active && activeMode === 'self-check' && <StudioAuthoredSelfCheck lines={active.lines} current={active.current} busy={busy} chapterIndex={active.system?.index}
        sourceName={active.sourceName} sourceSha={active.sourceSha} save={download} />}
      {active?.literalRows && active.sourceSha && activeMode === 'witness' && <StudioAuthoredWitness lines={active.lines}
        raw={active.literalRows} current={active.current} busy={busy} chapterIndex={active.system?.index ?? 0}
        title={chapter.title} sourceName={active.sourceName} sourceSha={active.sourceSha} save={download} />}
      {active && activeMode === 'timeline' && <StudioAuthoredTimeline lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} chapterIndex={active.system?.index} save={download} />}
      {active && activeMode === 'annal-record' && <StudioAuthoredAnnal lines={active.lines} current={active.current} busy={busy}
        chapterTitle={chapter.title} chapterIndex={active.system?.index} save={download} />}
      {active && activeMode === 'interview' && <StudioAuthoredInterview lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} chapterIndex={active.system?.index} save={download} />}
      {active && activeMode === 'procedure' && <StudioAuthoredProcedure lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title}
        chapterIndex={active.system?.index} sourceName={active.sourceName} sourceSha={active.sourceSha} save={download} />}
      {active && activeMode === 'reference-table' && <StudioAuthoredReferenceTable lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download} />}
      {active && activeMode === 'inline-figure' && <StudioInlineFigure rows={active.lines} chapterIndex={active.system?.index ?? 0}
        physical={active.literalRows} sourceName={active.sourceName} sourceSha={active.sourceSha} current={active.current} busy={busy} />}
      {active && activeMode === 'parallel-text' && <StudioParallelText rows={active.lines} chapterIndex={active.system?.index ?? 0}
        sourceName={active.sourceName} sourceSha={active.sourceSha} current={active.current} busy={busy} />}
      {active && activeMode === 'dramatic-script' && <StudioDramaticScript rows={active.lines} chapterIndex={active.system?.index ?? 0}
        sourceName={active.sourceName} sourceSha={active.sourceSha} current={active.current} busy={busy} />}
      {active && activeMode === 'verse' && <StudioAuthoredVerse lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download}
        companion={verse => active.sourceSha && <StudioAnnotatedVerse key={JSON.stringify(verse)} verse={verse} rows={active.lines}
          current={active.current} busy={busy} sourceName={active.sourceName} sourceSha={active.sourceSha} />} />}
      {active && activeMode === 'epigraph' && <StudioAuthoredEpigraph lines={active.lines} current={active.current} busy={busy} chapterTitle={chapter.title} save={download} />}
      {active?.system && activeMode === 'system-panel' &&
        <StudioAuthoredSystemPanel lines={active.lines} original={active.system.original} current={active.current} busy={busy}
          chapterIndex={active.system.index} chapterTitle={chapter.title} save={download} />}
      {active && handedOff === activeMode && handedOff !== 'interview' && handedOff !== 'dramatic-script' && handedOff !== 'parallel-text' && handedOff !== 'inline-figure' && handedOff !== 'procedure' && handedOff !== 'letter' && handedOff !== 'self-check' && handedOff !== 'witness' &&
        <StudioPythonPreviewHandoff sourceName={active.sourceName} mode={handedOff} />}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

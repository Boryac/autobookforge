import type { ArtworkInventory } from '../../core/epubArtwork';
import { EpubArtworkPanel } from './EpubArtworkPanel';
import { ImportNoteReviewPanel } from './ImportNoteReviewPanel';
import { ImportExtractedBlockReader } from './ImportExtractedBlockReader';
import { checkedEpubNoteReview, type EpubDuplicateNoteReview } from '../../core/epubDuplicateNotes';
import { matchesNoteRelinkPreview, previewImportOrdinalReview, verifiedRelinkText, type AtxNoteReview, type AtxOrdinalReview, type NoteLocator,
  type ImportNoteRelinkChoice, type ImportNoteRelinkPreview } from '../../core/importNoteReview';
import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { applyImportReview, chapterImportPreview, importChapterIssues, importReview, isDraftLanguageTag, moveReviewedChapter, moveReviewedChapterToPosition, reviewedChapterIndices, supportedImportPath, type ImportReview } from '../../core/importReview';
import { useFileDrop } from '../../filedrop';
import { api, isTauri } from '../../ipc';
import { useStudio } from '../../state/store';
import type { BookAst } from '../../types';
import { isStudioDraftPath, styleForDraft, type StoredDraftStyle } from '../../core/studioDraft';

type Stage = 'source' | 'review' | 'ready';
const markdownPath = (path: string) => /\.(?:md|markdown)$/i.test(path.trim());

export function ImportWizard() {
  const { lang, setView, ast, loadAst, captureImportWorkspace, busy, dirty, options, setOptions } = useStudio();
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [stage, setStage] = useState<Stage>('source');
  const [path, setPath] = useState('');
  const [includeArtwork, setIncludeArtwork] = useState(false);
  const [includeEpubNotes, setIncludeEpubNotes] = useState(false);
  const [epubNotes, setEpubNotes] = useState<{ report: EpubDuplicateNoteReview | null } | null>(null);
  const [epubBlockFocus, setEpubBlockFocus] = useState<{ chapterIndex: number; blockIndex: number; serial: number } | null>(null);
  const [useAtxHeadings, setUseAtxHeadings] = useState(false);
  const [includeNoteReview, setIncludeNoteReview] = useState(false);
  const [noteReview, setNoteReview] = useState<{ report: AtxNoteReview | null; ordinal?: AtxOrdinalReview } | null>(null);
  const [notePosition, setNotePosition] = useState<NoteLocator | null>(null);
  const [noteTarget, setNoteTarget] = useState('');
  const [stagedRelink, setStagedRelink] = useState<{
    generation: number; choice: ImportNoteRelinkChoice; preview: ImportNoteRelinkPreview;
  } | null>(null);
  const [reviewedAtxHeadings, setReviewedAtxHeadings] = useState(false);
  const [relinkHold, setRelinkHold] = useState(false);
  const [artwork, setArtwork] = useState<ArtworkInventory | null>(null);
  const [parsed, setParsed] = useState<BookAst | null>(null);
  const [draft, setDraft] = useState<ImportReview | null>(null);
  const [previewIndex, setPreviewIndex] = useState(0);
  const issues = useMemo(() => parsed ? importChapterIssues(parsed) : null, [parsed]);
  const ordinalReview = useMemo(() => parsed ? previewImportOrdinalReview(parsed, noteReview?.ordinal) : null, [parsed, noteReview]);
  const invalidIds = !!issues && !!(issues.blankId.total || issues.duplicateId.total);
  const previewPicker = useRef<HTMLSelectElement>(null);
  const previewChapter = parsed?.chapters[previewIndex];
  const preview = useMemo(() => previewChapter && chapterImportPreview(previewChapter), [previewChapter]);
  const [pending, setPending] = useState(false);
  const [over, setOver] = useState(false);
  const [error, setError] = useState('');
  const [receipt, setReceipt] = useState('');
  const [restoredStyle, setRestoredStyle] = useState<StoredDraftStyle | null>(null);
  const reviewOrder = useMemo(() => parsed && draft ? reviewedChapterIndices(parsed, draft) : [], [parsed, draft]);
  const canReorder = !!parsed && !!draft && !invalidIds && !restoredStyle && !parsed.studio_volumes?.length && reviewOrder.length > 1;
  const draftPosition = reviewOrder.indexOf(previewIndex);
  const [moveTarget, setMoveTarget] = useState('');
  const directPosition = /^[1-9][0-9]{0,7}$/.test(moveTarget) ? Number(moveTarget) : 0;
  const directAvailable = canReorder && draftPosition >= 0 && directPosition > 0
    && directPosition <= reviewOrder.length && directPosition !== draftPosition + 1;
  useLayoutEffect(() => { setMoveTarget(''); }, [parsed, previewIndex, draftPosition]);
  const freshEpub = parsed?.source_kind === 'epub' && !restoredStyle;
  const languageOverride = draft?.draftLanguage?.trim();
  const invalidLanguage = !!(freshEpub && languageOverride && !isDraftLanguageTag(languageOverride));
  const sourceEdition = freshEpub ? [
    { field: 'publisher', value: parsed.publisher, label: copy('原出版者', 'Original publisher') },
    { field: 'isbn', value: parsed.isbn, label: copy('原 ISBN', 'Original ISBN') },
    { field: 'publish_date', value: parsed.publish_date, label: copy('原出版日期', 'Original publication date') },
  ].filter(row => row.value?.trim()) : [];
  const [reviewedCopy, setReviewedCopy] = useState<{ manuscript: BookAst; style: StoredDraftStyle } | null>(null);
  const [destination, setDestination] = useState('');
  const [savedPath, setSavedPath] = useState('');
  const scanLock = useRef(false);
  const desktop = isTauri();
  const mounted = useRef(false);
  const latestReview = useRef({ parsed, draft, stagedRelink });
  latestReview.current = { parsed, draft, stagedRelink };
  useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  function moveDirectly() {
    if (!parsed || !draft || !directAvailable || pending || busy || scanLock.current) return;
    setDraft(moveReviewedChapterToPosition(parsed, draft, previewIndex, directPosition));
  }

  async function scan(candidate: string) {
    if (busy || scanLock.current) return;
    if (!desktop) {
      setError(copy('网页版不读取本地书稿。请在桌面版导入，或打开示例。', 'Browser Studio cannot read local manuscripts. Use the desktop app or open a sample.'));
      return;
    }
    const source = candidate.trim();
    const resuming = isStudioDraftPath(source);
    if (!supportedImportPath(source) && !resuming) {
      setError(copy('请选择 TXT、Markdown、EPUB 或 .abfstudio 文件。', 'Choose TXT, Markdown, EPUB, or a .abfstudio draft.'));
      return;
    }
    const atxHeadings = useAtxHeadings && markdownPath(source) && source === path.trim();
    const wantsNoteReview = atxHeadings && includeNoteReview;
    const wantsEpubNotes = !includeArtwork && includeEpubNotes && !resuming && /\.epub$/i.test(source) && source === path.trim();
    if (source !== path.trim()) {
      setUseAtxHeadings(false);
      setIncludeNoteReview(false);
    }
    scanLock.current = true;
    setPath(source);
    setIncludeEpubNotes(false);
    setEpubNotes(null);
    setEpubBlockFocus(null);
    setReviewedAtxHeadings(false);
    setNoteReview(null);
    setNotePosition(null);
    setNoteTarget('');
    setStagedRelink(null);
    setRelinkHold(false);
    setStage('source');
    setParsed(null);
    setArtwork(null);
    setDraft(null);
    setPreviewIndex(0);
    setRestoredStyle(null);
    setReviewedCopy(null);
    setSavedPath('');
    setDestination('');
    setError('');
    setPending(true);
    try {
      const stored = resuming ? await api.openStudioDraft(source) : null;
      const epubNoteIntake = wantsEpubNotes ? await api.inspectEpubDuplicateNotes(source) : null;
      if (wantsEpubNotes && (epubNoteIntake?.manuscript?.source_kind !== 'epub' || !Array.isArray(epubNoteIntake.manuscript.chapters))) {
        throw new Error(copy('注释核对未返回可审阅的 EPUB 草稿。', 'The note review did not return a reviewable EPUB draft.'));
      }
      const artIntake = !stored && includeArtwork && /\.epub$/i.test(source) ? await api.inspectEpubArt(source) : null;
      const noteIntake = wantsNoteReview ? await api.inspectAtxNotes(source) : null;
      if (wantsNoteReview && (!noteIntake?.manuscript || !Array.isArray(noteIntake.manuscript.chapters))) {
        throw new Error(copy('\u6ce8\u91ca\u6838\u5bf9\u6682\u4e0d\u53ef\u7528\u3002\u8bf7\u5173\u95ed\u6b64\u9009\u9879\u540e\u91cd\u8bd5\u3002',
          'Note review is unavailable. Retry without the note review option.'));
      }
      const book = stored?.manuscript ?? epubNoteIntake?.manuscript ?? artIntake?.manuscript ?? noteIntake?.manuscript ?? await (atxHeadings
        ? api.ingestBook(source, 'markdown_atx_hierarchy') : api.ingestBook(source));
      if (stored) setRestoredStyle(stored.style);
      if (!book.chapters.length) throw new Error(copy('没有识别到章节。', 'No chapters were found.'));
      setParsed(book);
      setEpubNotes(epubNoteIntake ? { report: checkedEpubNoteReview(book, epubNoteIntake.epub_note_review) } : null);
      setArtwork(artIntake?.artwork ?? null);
      setIncludeArtwork(false);
      setUseAtxHeadings(false);
      setIncludeNoteReview(false);
      setNoteReview(wantsNoteReview ? { report: noteIntake?.note_review ?? null, ordinal: noteIntake?.ordinal_review } : null);
      setReviewedAtxHeadings(atxHeadings);
      setDraft(importReview(book));
      setStage('review');
    } catch (e) {
      setError(copy('解析失败：', 'Could not parse: ') + (e instanceof Error ? e.message : String(e)));
    } finally {
      scanLock.current = false;
      setPending(false);
    }
  }
  useFileDrop((candidate) => void scan(candidate), setOver);

  async function stageNoteRelink() {
    if (!parsed || !notePosition || !notePosition.relinkGeneration || !notePosition.targetIds
        || invalidIds || relinkHold || busy || scanLock.current) return;
    const target = Number(noteTarget);
    if (!notePosition.targetIds.includes(target)) return;
    const current = parsed.chapters[notePosition.sourceChapterIndex];
    if (!current?.blocks[notePosition.blockIndex]) return;
    const generation = notePosition.relinkGeneration;
    const choice: ImportNoteRelinkChoice = {
      source_chapter_index: notePosition.sourceChapterIndex, block_index: notePosition.blockIndex,
      normalized_block_utf8: { start: notePosition.byteStart, end: notePosition.byteEnd },
      expected_marker: notePosition.literal, unresolved_note_id: notePosition.noteId, target_note_id: target,
    };
    scanLock.current = true;
    setPending(true);
    setStagedRelink(null);
    setError('');
    try {
      const preview = await api.previewImportNoteRelink(generation, choice, current);
      if (!matchesNoteRelinkPreview(preview, choice, current.id)) throw new Error('RELINK_PREVIEW_MISMATCH');
      setStagedRelink({ generation, choice, preview });
    } catch {
      setError(copy('\u4e0d\u80fd\u6821\u9a8c\u8fd9\u5904\u6ce8\u91ca\u94fe\u63a5\u3002\u8bf7\u91cd\u65b0\u5bfc\u5165\u540e\u6838\u5bf9\u3002',
        'This note relink could not be verified. Reimport before reviewing it again.'));
    } finally {
      scanLock.current = false;
      setPending(false);
    }
  }

  async function confirm() {
    if (!parsed || !draft || busy || invalidIds || invalidLanguage || relinkHold || scanLock.current) return;
    const relink = stagedRelink;
    const workspaceIsCurrent = captureImportWorkspace(ast, options);
    const stillApproved = () => mounted.current && workspaceIsCurrent() &&
      latestReview.current.parsed === parsed && latestReview.current.draft === draft &&
      latestReview.current.stagedRelink === relink;
    const holdWorkspaceChange = () => {
      if (!mounted.current) return;
      if (relink) {
        setStagedRelink(null);
        setRelinkHold(true);
      }
      setError(relink
        ? copy('当前工作区已变化，未载入新稿。请重新导入并核对注释。', 'The active workspace changed. No draft was opened. Reimport to review the note again.')
        : copy('当前工作区已变化，未载入新稿。请重新确认。', 'The active workspace changed. No draft was opened. Review and confirm again.'));
    };
    if (!stillApproved()) {
      holdWorkspaceChange();
      return;
    }
    if (relink) {
      scanLock.current = true;
      setPending(true);
    }
    try {
      let reviewed = applyImportReview(parsed, draft);
      if (relink) {
        const current = parsed.chapters[relink.choice.source_chapter_index];
        const originalBlock = current?.blocks[relink.choice.block_index];
        if (!originalBlock || current.id !== relink.preview.chapter_id) throw new Error('RELINK_STALE');
        const result = await api.confirmImportNoteRelink(relink.generation, relink.preview.preview_id, current);
        if (!stillApproved()) {
          holdWorkspaceChange();
          return;
        }
        const after = verifiedRelinkText(originalBlock.text, result, relink.preview, relink.choice);
        if (after === null) throw new Error('RELINK_STALE');
        reviewed = { ...reviewed, chapters: reviewed.chapters.map(chapter => chapter.id === current.id
          ? { ...chapter, blocks: chapter.blocks.map((block, i) => i === relink.choice.block_index
            ? { ...block, text: after } : block) }
          : chapter) };
      }
      const style = styleForDraft(restoredStyle ?? options);
      loadAst(reviewed);
      if (restoredStyle) setOptions(style);
      setReviewedCopy({ manuscript: reviewed, style });
      setReceipt(reviewed.title);
      setError('');
      setStagedRelink(null);
      setStage('ready');
    } catch {
      if (!mounted.current) return;
      if (relink) {
        setStagedRelink(null);
        setRelinkHold(true);
        setError(copy('注释链接已失效或校验不一致。草稿未打开；请重新导入后核对。',
          'The note relink expired or did not match. No draft was opened; reimport and review it again.'));
        return;
      }
      setError(copy('书名和章节标题不能为空。', 'Book and chapter titles cannot be empty.'));
    } finally {
      if (relink) {
        scanLock.current = false;
        if (mounted.current) setPending(false);
      }
    }
  }

  async function saveReviewedCopy() {
    if (!reviewedCopy || busy || scanLock.current || !desktop) return;
    const target = destination.trim();
    if (!isStudioDraftPath(target)) {
      setError(copy('请输入以 .abfstudio 结尾的新文件路径。', 'Enter a new file path ending in .abfstudio.'));
      return;
    }
    scanLock.current = true;
    setPending(true);
    setError('');
    setSavedPath('');
    try {
      const path = await api.saveStudioDraft(target, reviewedCopy.manuscript, reviewedCopy.style);
      setSavedPath(path);
    } catch (e) {
      setError(copy('未能另存：', 'Could not save: ') + (e instanceof Error ? e.message : String(e)));
    } finally {
      scanLock.current = false;
      setPending(false);
    }
  }

  const stageLabels = [
    copy('解析预检', 'Parse'),
    copy('确认与纠偏', 'Review'),
    copy('载入工作台', 'Open in Studio'),
  ];
  const current = stage === 'source' ? 0 : stage === 'review' ? 1 : 2;
  const box: React.CSSProperties = { marginTop: 12, padding: 12, borderRadius: 12, border: '1px solid var(--separator, #d3d4d7)' };
  const control: React.CSSProperties = { display: 'block', marginTop: 4, padding: 8, width: '100%', boxSizing: 'border-box' };

  return (
    <section aria-labelledby="import-wizard-title" className={over ? 'dropzone dragover' : ''} style={box}>
      <h2 id="import-wizard-title" style={{ margin: '0 0 8px', fontSize: 14 }}>{copy('导入存量书稿', 'Import an existing manuscript')}</h2>
      <ol aria-label={copy('导入步骤', 'Import stages')} style={{ display: 'flex', gap: '6px 18px', flexWrap: 'wrap', margin: '0 0 12px', padding: '0 0 0 18px', fontSize: 12 }}>
        {stageLabels.map((label, i) => <li key={i} aria-current={i === current ? 'step' : undefined} style={{ fontWeight: i === current ? 700 : 400 }}>{label}</li>)}
      </ol>
      {stage === 'source' && (
        desktop ? (
          <form onSubmit={e => { e.preventDefault(); void scan(path); }}>
            <label>{copy('拖入书稿，或输入本地文件路径', 'Drop a manuscript, or enter its local path')}
              <input value={path} onChange={e => { setPath(e.target.value); setUseAtxHeadings(false); setIncludeNoteReview(false); setIncludeEpubNotes(false); }} style={control} disabled={pending} placeholder={copy('TXT、Markdown、EPUB 或 .abfstudio', 'TXT, Markdown, EPUB, or .abfstudio')} required />
            </label>
            <label style={{ display: 'block', marginTop: 8 }}>
              <input id="import-epub-artwork" type="checkbox" checked={includeArtwork} onChange={e => setIncludeArtwork(e.target.checked)} disabled={pending || includeEpubNotes} />{' '}
              {copy('\u540c\u65f6\u67e5\u770b EPUB \u63d2\u56fe\u6e05\u5355\uff08\u4e0d\u63d0\u53d6\u56fe\u7247\uff09', 'Also inspect EPUB artwork (no files are extracted)')}
            </label>
            {/\.epub$/i.test(path.trim()) && <label style={{ display: 'block', marginTop: 8 }}>
              <input id="import-epub-note-review" type="checkbox" checked={includeEpubNotes}
                onChange={e => setIncludeEpubNotes(e.target.checked)} disabled={pending || includeArtwork} />{' '}
              {copy('核对因重复目标而未转换的 EPUB 注释（Windows x64；与插图核对二选一）',
                'Review EPUB notes left unresolved by duplicate targets (Windows x64; choose notes or artwork)')}
            </label>}
            {markdownPath(path) && <label style={{ display: 'block', marginTop: 8 }}>
              <input id="import-atx-headings" type="checkbox" checked={useAtxHeadings} onChange={e => { setUseAtxHeadings(e.target.checked); if (!e.target.checked) setIncludeNoteReview(false); }} disabled={pending} />{' '}
              {copy('\u7528 # \u5206\u7ae0\uff0c\u4fdd\u7559 ## \u5c0f\u8282\uff08\u4ec5\u8bc6\u522b ATX \u6807\u9898\uff09', 'Use # for chapters and keep ## as subsections (ATX headings only)')}
            </label>}
            {markdownPath(path) && useAtxHeadings && <label style={{ display: 'block', marginTop: 8 }}>
              <input id="import-atx-note-review" type="checkbox" checked={includeNoteReview} onChange={e => setIncludeNoteReview(e.target.checked)} disabled={pending} />{' '}
              {copy('同时核对数字注释和章节编号（只读）', 'Also review numeric notes and chapter numbering (read-only)')}
            </label>}
            <button type="submit" className="btn-secondary" style={{ marginTop: 8 }} disabled={pending || busy}>{pending ? copy('解析中…', 'Parsing…') : copy('解析或打开书稿', 'Parse or open manuscript')}</button>
          </form>
        ) : <p>{copy('本地书稿导入请使用桌面版；网页版可查看示例。', 'Use desktop Studio for local manuscripts, or open a sample in the browser.')}</p>
      )}
      {stage === 'review' && parsed && draft && (
        <div>
          <p>{parsed.source_kind.toUpperCase()} {parsed.source_encoding ? ` · ${parsed.source_encoding}` : ''} · {copy(`${parsed.chapters.length} 章 / ${parsed.total_blocks} 个内容块`, `${parsed.chapters.length} chapters / ${parsed.total_blocks} blocks`)}</p>
          {reviewedAtxHeadings && <p>{copy('\u5df2\u6309 # \u5206\u7ae0\uff1b## \u53ca\u66f4\u6df1\u6807\u9898\u4fdd\u7559\u5728\u7ae0\u5185\u3002', 'Parsed with # as chapters; ## and deeper headings remain in their chapter.')}</p>}
          {ordinalReview && <section id="import-atx-ordinal-review" aria-labelledby="import-atx-ordinal-title">
            <h3 id="import-atx-ordinal-title">{copy('原稿章节编号核对', 'Source chapter numbering review')}</h3>
            <p>{copy(`发现 ${ordinalReview.total} 处编号变化。此提示不判定缺章，也不修改或重排书稿。`,
              `${ordinalReview.total} numbering observations. This does not establish missing chapters or change or reorder the manuscript.`)}</p>
            {ordinalReview.total > ordinalReview.findings.length && <p>{copy('只列出前 64 处原稿位置。', 'Only the first 64 source locations are listed.')}</p>}
            {ordinalReview.findings.length > 0 && <ul>{ordinalReview.findings.map(row => <li key={row.source_chapter_index}>
              <button type="button" className="btn-secondary" aria-controls="import-chapter-preview" disabled={pending || busy} onClick={() => {
                if (scanLock.current) return;
                setPreviewIndex(row.source_chapter_index);
                setNotePosition(null); setEpubBlockFocus(null);
                previewPicker.current?.focus();
              }}>{copy(`定位原稿第 ${row.source_chapter_index + 1} 章`, `Locate source chapter ${row.source_chapter_index + 1}`)}</button>{' '}
              {row.kind === 'gap' ? copy('编号跳跃', 'Numbering gap') : row.kind === 'duplicate'
                ? copy('编号重复', 'Repeated number') : copy('编号回退（也可能是重置）', 'Number steps back (possibly a reset)')}{' '}
              {row.previous} → {row.current}{' '}
              <code>UTF-8 [{row.source_utf8.start}, {row.source_utf8.end})</code>
            </li>)}</ul>}
          </section>}
          {artwork && <EpubArtworkPanel inventory={artwork} copy={copy} />}
          {noteReview && <ImportNoteReviewPanel book={parsed} report={noteReview.report} copy={copy} locate={position => {
            if (scanLock.current) return;
            setPreviewIndex(position.sourceChapterIndex);
            setNotePosition(position);
            setNoteTarget('');
            setStagedRelink(null);
            previewPicker.current?.focus();
          }} />}
          {parsed.source_kind === 'epub' && <p>{copy('这里只核对已提取的文字、章节和元数据，不保证原书的插图与注释完整保留。', 'Review extracted text, chapters, and metadata here. Original illustrations and notes are not guaranteed to carry over.')}</p>}
          <label>{copy('书名', 'Title')}<input style={control} value={draft.title} disabled={pending || busy} onChange={e => { if (!scanLock.current) setDraft({ ...draft, title: e.target.value }); }} /></label>
          <label>{copy('作者', 'Author')}<input style={control} value={draft.author} disabled={pending || busy} onChange={e => { if (!scanLock.current) setDraft({ ...draft, author: e.target.value }); }} /></label>
          <label>{copy('版权说明', 'Rights statement')}<input style={control} value={draft.rights} disabled={pending || busy} onChange={e => { if (!scanLock.current) setDraft({ ...draft, rights: e.target.value }); }} /></label>
          {freshEpub && <div style={{ margin: '10px 0' }}>
            <p id="import-original-language" style={{ overflowWrap: 'anywhere' }}>
              {copy('原书声明的语言：', 'Original language declaration: ')}
              {parsed.language?.trim()
                ? parsed.language.slice(0, 120).replace(/[\uD800-\uDBFF]$/, '') + (parsed.language.length > 120 ? '…' : '')
                : copy('未声明', 'Not declared')}
            </p>
            <label>{copy('新草稿的语言标签', 'Language tag for this draft')}
              <input id="import-draft-language" style={control}
                value={draft.draftLanguage ?? ''} maxLength={63} placeholder="zh-Hant-TW"
                aria-invalid={invalidLanguage} aria-describedby={invalidLanguage ? 'import-draft-language-error' : 'import-draft-language-hint'}
                disabled={pending || busy} onChange={e => setDraft({ ...draft, draftLanguage: e.target.value })} />
            </label>
            <small id="import-draft-language-hint">{copy('留空保留原值，不会自动补全。', 'Leave blank to keep the original value, including an unset language.')}</small>
            {invalidLanguage && <p id="import-draft-language-error" role="alert">{copy('请输入有效语言标签，例如 zh-Hant-TW 或 en-US，或留空。', 'Enter a valid language tag such as zh-Hant-TW or en-US, or leave it blank.')}</p>}
          </div>}
          {sourceEdition.length > 0 && <details id="import-source-edition" style={{ margin: '10px 0' }}>
            <summary>{copy('核对原版出版信息', 'Review original edition metadata')}</summary>
            <dl style={{ overflowWrap: 'anywhere' }}>
              {sourceEdition.map(({ field, value, label }) => <div key={field}>
                <dt>{label}</dt><dd>{value && value.length > 240 ? value.slice(0, 240).replace(/[\uD800-\uDBFF]$/, '') + '…' : value}</dd>
              </div>)}
            </dl>
            <label><input type="checkbox" checked={draft.omitSourceEdition ?? false}
              disabled={pending || busy} onChange={e => setDraft({ ...draft, omitSourceEdition: e.target.checked })} />{' '}
              {copy('新草稿不沿用原版出版者、ISBN 和出版日期', 'Omit the original publisher, ISBN, and publication date from this draft')}
            </label>
            <p>{copy('仅在确认后修改新草稿，原书和版权说明不变。', 'This only changes the new draft after confirmation. The original book and rights statement stay unchanged.')}</p>
          </details>}
          <details style={{ margin: '10px 0' }}>
            <summary>{copy('核对章节目录', 'Review the chapter list')}</summary>
            <ol style={{ maxHeight: 240, overflow: 'auto', paddingLeft: 26 }}>
              {reviewOrder.map((sourceIndex, i) => { const chapter = parsed.chapters[sourceIndex]; return <li key={sourceIndex}><input disabled={invalidIds || pending || busy} aria-label={copy(`第 ${i + 1} 章标题`, `Chapter ${i + 1} title`)} style={control} value={invalidIds ? chapter.title : draft.chapters[chapter.id]} onChange={e => { if (!scanLock.current) setDraft({ ...draft, chapters: { ...draft.chapters, [chapter.id]: e.target.value } }); }} /></li>; })}
            </ol>
          </details>
          {issues && (invalidIds || issues.empty.total > 0) && <section aria-label={copy('导入问题定位', 'Import issue locations')}>
            {([
              ['blankId', copy('章节编号为空', 'Blank chapter IDs')],
              ['duplicateId', copy('章节编号重复', 'Duplicate chapter IDs')],
              ['empty', copy('未提取到文本块', 'Chapters without extracted blocks')],
            ] as const).map(([code, label]) => {
              const group = issues[code];
              if (!group.total) return null;
              return <details key={code}>
                <summary>{label} ({group.total})</summary>
                <ul style={{ maxHeight: 160, overflow: 'auto' }}>{group.indices.map(index => <li key={index}>
                  <button className="btn-secondary" type="button" aria-controls="import-chapter-preview" onClick={() => {
                    setPreviewIndex(index);
                    setNotePosition(null);
                    previewPicker.current?.focus();
                  }}>{copy(`查看原书第 ${index + 1} 章`, `Inspect source chapter ${index + 1}`)}
                    {' · '}{parsed.chapters[index].title}</button>
                </li>)}</ul>
                {group.total > group.indices.length && <p>{copy('仅列出前 24 处，其余章节可用下方选择框查看。',
                  'Only the first 24 locations are listed. Use the chapter picker below to inspect others.')}</p>}
              </details>;
            })}
          </section>}
          {epubNotes && <details id="epub-duplicate-note-review" open data-available={!!epubNotes.report}>
            <summary>{copy('EPUB 重复注释目标核对', 'Review duplicate EPUB note targets')}</summary>
            {!epubNotes.report ? <p>{copy('没有收到可核实的核对结果。', 'No verifiable note review result was returned.')}</p> : <>
              <p role="status">{copy(`已确认 ${epubNotes.report.literal_fallbacks} 处引用因目标重复而保留为文字。`,
                `${epubNotes.report.literal_fallbacks} references were kept as text because their targets were duplicated.`)}</p>
              {epubNotes.report.locations_truncated && <p>{copy('仅列出前 24 个文本块位置。', 'Only the first 24 affected blocks are listed.')}</p>}
              {epubNotes.report.unassessed_note_members > 0 && <p>{copy('部分含注释的内容未能核实，结果不代表完整检查。', 'Some note-bearing content could not be checked; this review is incomplete.')}</p>}
              <ul>{epubNotes.report.locations.map(({ chapter_index, block_index, references }) =>
                <li key={`${chapter_index}:${block_index}`}><button type="button" className="btn-secondary" aria-controls="import-chapter-preview" onClick={() => {
                  setPreviewIndex(chapter_index);
                  setEpubBlockFocus(previous => ({ chapterIndex: chapter_index, blockIndex: block_index, serial: (previous?.serial ?? 0) + 1 }));
                  previewPicker.current?.focus();
                }}>{copy(`提取后第 ${chapter_index + 1} 章 · 第 ${block_index + 1} 块（${references} 处）`,
                  `Extracted chapter ${chapter_index + 1} · Block ${block_index + 1} (${references})`)}</button></li>)}</ul>
              <p>{copy('仅检查已提取文本中能确认的重复目标，不改写任何链接。', 'Checks only confirmed duplicate targets in extracted text. Links are not rewritten.')}</p>
            </>}
          </details>}
          {preview && <section id="import-chapter-preview" aria-label={copy('章节文本抽查', 'Chapter text preview')}>
            <label htmlFor="import-preview-chapter">{copy('抽查提取的章节', 'Inspect extracted chapter')}</label>
            <select ref={previewPicker} id="import-preview-chapter" value={previewIndex} onChange={e => { setPreviewIndex(Number(e.target.value)); setNotePosition(null); setEpubBlockFocus(null); }} style={control}>
              {reviewOrder.map((sourceIndex, index) => { const chapter = parsed.chapters[sourceIndex]; return <option key={sourceIndex} value={sourceIndex}>
                {index + 1}. {invalidIds ? chapter.title : draft.chapters[chapter.id]}
              </option>; })}
            </select>
            {notePosition && notePosition.sourceChapterIndex === previewIndex && <p role="status">
              {copy(`\u539f\u987a\u5e8f\u7b2c ${notePosition.sourceChapterIndex + 1} \u7ae0\uff0c\u63d0\u53d6\u7684\u6587\u672c\u5757 ${notePosition.blockIndex + 1}\uff0cUTF-8 \u5b57\u8282 [${notePosition.byteStart}, ${notePosition.byteEnd})\uff1a`,
                `Source chapter ${notePosition.sourceChapterIndex + 1}, extracted block ${notePosition.blockIndex + 1}, UTF-8 bytes [${notePosition.byteStart}, ${notePosition.byteEnd}): `)}
              <code>{notePosition.literal}</code>
            </p>}
            {notePosition?.sourceChapterIndex === previewIndex && !!notePosition.targetIds?.length && !invalidIds && !relinkHold
              && <div style={{ margin: '8px 0' }}>
                <label htmlFor="import-note-target">{copy('\u9009\u62e9\u672c\u7ae0\u5df2\u6709\u6ce8\u91ca\u4f5c\u4e3a\u76ee\u6807', 'Choose an existing note in this chapter')}</label>
                <select id="import-note-target" value={noteTarget} disabled={pending || busy}
                  onChange={e => { setNoteTarget(e.target.value); setStagedRelink(null); }} style={control}>
                  <option value="">{copy('\u9009\u62e9\u76ee\u6807\u6ce8\u91ca', 'Select a target note')}</option>
                  {notePosition.targetIds.map(id => <option key={id} value={id}>{'[^' + id + ']'}</option>)}
                </select>
                <button id="import-note-stage" type="button" className="btn-secondary" disabled={!noteTarget || pending || busy}
                  onClick={() => void stageNoteRelink()}>{copy('\u9884\u89c8\u94fe\u63a5\u66f4\u6b63', 'Preview this relink')}</button>
              </div>}
            {stagedRelink && <p role="status">
              {copy('\u4ec5\u66f4\u6b63\u6240\u9009\u7684\u8fd9\u5904\uff0c\u786e\u8ba4\u540e\u624d\u5e94\u7528\u5230\u8349\u7a3f\uff1a', 'Only this occurrence will change in the draft when you confirm: ')}
              <code>{stagedRelink.preview.old_marker}</code> → <code>{stagedRelink.preview.replacement_marker}</code>{' '}
              <button type="button" className="btn-secondary" disabled={pending || busy} onClick={() => setStagedRelink(null)}>
                {copy('\u53d6\u6d88\u6b64\u66f4\u6b63', 'Discard this correction')}</button>
            </p>}
            {canReorder && <div role="group" aria-label={copy('\u8349\u7a3f\u7ae0\u8282\u987a\u5e8f', 'Draft chapter order')} style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              <button id="import-chapter-move-earlier" type="button" className="btn-secondary" disabled={pending || busy || draftPosition <= 0}
                onClick={() => setDraft(moveReviewedChapter(parsed, draft, previewIndex, -1))}>{copy('\u4e0a\u79fb\u672c\u7ae0', 'Move chapter earlier')}</button>
              <button id="import-chapter-move-later" type="button" className="btn-secondary" disabled={pending || busy || draftPosition < 0 || draftPosition >= reviewOrder.length - 1}
                onClick={() => setDraft(moveReviewedChapter(parsed, draft, previewIndex, 1))}>{copy('\u4e0b\u79fb\u672c\u7ae0', 'Move chapter later')}</button>
              <label htmlFor="import-chapter-move-position">{copy('移至第几章', 'Move to chapter position')}
                <input id="import-chapter-move-position" type="text" inputMode="numeric" maxLength={8}
                  value={moveTarget} disabled={pending || busy} aria-describedby="import-chapter-move-range"
                  onChange={event => setMoveTarget(event.currentTarget.value)}
                  onKeyDown={event => { if (event.key === 'Enter' && !event.nativeEvent.isComposing) { event.preventDefault(); moveDirectly(); } }} />
              </label>
              <button id="import-chapter-move-direct" type="button" className="btn-secondary" disabled={pending || busy || !directAvailable}
                onClick={moveDirectly}>{copy('移动到指定位置', 'Move to position')}</button>
              <span id="import-chapter-move-range">{copy('范围：1–' + reviewOrder.length, 'Range: 1–' + reviewOrder.length)}</span>
            </div>}
            {draft.chapterOrder && <p role="status">{copy('\u4ec5\u8c03\u6574\u5f85\u786e\u8ba4\u7684\u8349\u7a3f\u987a\u5e8f\u3002\u539f\u4e66\u3001\u5bfc\u5165\u95ee\u9898\u4e0e\u56fe\u7247\u4f4d\u7f6e\u4e0d\u53d8\u3002',
              'Order changed in this draft review only. The source, import issue positions, and artwork locations are unchanged.')}</p>}
            <p>{copy(`识别到 ${preview.total} 个文本块。`, `${preview.total} detected blocks.`)}</p>
            {preview.total === 0 && <p>{copy('未提取到文本块。', 'No blocks were extracted.')}</p>}
            <ol>{preview.snippets.map(({ text, clipped }, index) => <li key={index} style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
              {text ? <>{text}{clipped && '…'}</> : copy('（无正文）', '(no text)')}
            </li>)}</ol>
            {preview.partial && <p>{copy('只显示前三个块的开头，未删改任何内容。', 'This is a sample of the first three blocks, not a change to the text.')}</p>}
            {previewChapter && <ImportExtractedBlockReader key={`${previewIndex}:${epubBlockFocus?.serial ?? 0}`}
              chapter={previewChapter} copy={copy}
              openAtBlock={epubBlockFocus?.chapterIndex === previewIndex ? epubBlockFocus.blockIndex : undefined} />}
          </section>}
          {invalidIds && <p role="alert">{copy('发现重复或空白章节编号。请检查来源或另存修复后的副本后重新导入；当前书稿未更改。',
            'Duplicate or blank chapter IDs. Check the source or reimport a repaired copy. Your current manuscript is unchanged.')}</p>}
          {dirty && <p>{copy('确认载入会替换当前书稿及其未保存的修改。', 'Opening this manuscript will replace the current work and its unsaved changes.')}</p>}
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            <button id="import-review-back" className="btn-secondary" disabled={pending} onClick={() => { setStage('source'); setUseAtxHeadings(false); setIncludeNoteReview(false); setReviewedAtxHeadings(false); setStagedRelink(null); setError(''); }}>{copy('返回选择书稿', 'Choose another manuscript')}</button>
            <button className="btn-vermilion" disabled={busy || pending || invalidIds || invalidLanguage || relinkHold} onClick={() => void confirm()}>{copy('确认并载入工作台', 'Confirm and open in Studio')}</button>
          </div>
        </div>
      )}
      {stage === 'ready' && (
        <div>
          <p role="status">{copy(`已载入《${receipt}》。原文件未修改。`, `“${receipt}” is open. The original file was not changed.`)}</p>
          <button className="btn-secondary" onClick={e => setView('layout', e.currentTarget)}>{copy('开始排版', 'Start layout')}</button>{' '}
          <button className="btn-secondary" disabled={pending} onClick={() => { setStage('source'); setPath(''); setUseAtxHeadings(false); setIncludeNoteReview(false); setReviewedAtxHeadings(false); setParsed(null); setDraft(null); setError(''); }}>{copy('导入另一本书', 'Import another book')}</button>
          {desktop && reviewedCopy && <form onSubmit={e => { e.preventDefault(); void saveReviewedCopy(); }} style={{ marginTop: 12 }}>
            <label>{copy('另存审阅稿：输入新文件完整路径', 'Save reviewed draft as: enter a new absolute path')}
              <input value={destination} onChange={e => setDestination(e.target.value)} style={control} disabled={pending} required
                placeholder={copy('示例：C:\\Books\\我的草稿.abfstudio', 'Example: C:\\Books\\My draft.abfstudio')} />
            </label>
            <p>{copy('保留本次审阅后的元数据、章节顺序和 ID、已提取内容及排版设置。不打包原书的图片、注释资源、输出路径或修订队列。不会覆盖现有文件。', 'Keeps reviewed metadata, chapter order and IDs, extracted content, and layout settings. Source images, note files, output paths, and review queues are not bundled. Existing files are never replaced.')}</p>
            <button type="submit" className="btn-secondary" disabled={pending || busy}>{pending ? copy('正在另存…', 'Saving…') : copy('另存审阅稿', 'Save reviewed draft as')}</button>
            {savedPath && <p role="status" style={{ overflowWrap: 'anywhere' }}>{copy('已保存，可在导入入口重新打开：', 'Saved. Reopen through Import: ')} <code>{savedPath}</code></p>}
          </form>}
        </div>
      )}
      {error && <p role="alert" style={{ marginBottom: 0 }}>{error}</p>}
    </section>
  );
}

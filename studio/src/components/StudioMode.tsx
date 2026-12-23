import { useLayoutEffect, useRef, useState } from 'react';
import { api, isTauri } from '../ipc';
import { preflightBlockMessage, studioEpubOptions } from '../core/preflight';
import { uniqueChapterIndex, useStudio, type DraftImportOrigin } from '../state/store';
import { BUILTIN_SAMPLE } from '../samples';
import { StudioSamplePracticeDownload } from './StudioSamplePracticeDownload';
import { StudioChapterBatchMove } from './StudioChapterBatchMove';
import { StudioFixedLayoutPlan } from './StudioFixedLayoutPlan';
import { StudioLocalEpubSeries } from './StudioLocalEpubSeries';
import { StudioExplicitLayoutCandidate } from './StudioExplicitLayoutCandidate';
import { StudioEditorialDesignGate } from './StudioEditorialDesignGate';
import { StudioAuthorStructureSkills } from './StudioAuthorStructureSkills';
import { StudioCorrectionEvidence } from './StudioCorrectionEvidence';
import { StudioGoldReviewPacket } from './StudioGoldReviewPacket';
import { StudioOfflineRuleReview } from './StudioOfflineRuleReview';
import { StudioChapterWatermarks } from './StudioChapterWatermarks';
import { StudioAuthoredComposition } from './StudioAuthoredComposition';
import { StudioChapterArtStack } from './StudioChapterArtStack';
import { StudioChapterOpeners } from './StudioChapterOpeners';
import { StudioIllustratedLesson } from './StudioIllustratedLesson';
import { StudioAuthoredBibliography } from './StudioAuthoredBibliography';
import { StudioAuthoredCodeExample } from './StudioAuthoredCodeExample';
import { StudioAuthoredResearchFolio } from './StudioAuthoredResearchFolio';
import { StudioAuthoredCastfolio } from './StudioAuthoredCastfolio';
import { StudioAuthoredGlossary } from './StudioAuthoredGlossary';
import { StudioAuthoredSidenote } from './StudioAuthoredSidenote';
import { OutlineTree } from './OutlineTree';
import { PreviewPane } from './PreviewPane';
import { PortableStudioDraft } from './PortableStudioDraft';
import { StudioStrictUtf8Intake } from './StudioStrictUtf8Intake';
import { StudioTextCleaningWorkbench } from './StudioTextCleaningWorkbench';
import type { BeginNativeStructure } from './StudioNativeNavigationReview';
import { StudioExerciseEdition } from './StudioExerciseEdition';
import { StudioPublicEditionHistory } from './StudioPublicEditionHistory';
import { StudioFontIntakeReview } from './StudioFontIntakeReview';
import { StudioPublicEpubSample } from './StudioPublicEpubSample';
import { BookMetadataEditor } from './BookMetadataEditor';
import { StudioImportProvenance } from './StudioImportProvenance';
import { EpubImportDetails } from './EpubImportDetails';
import { StudioChapterStructureEditor, type ChapterStructureCommand } from './StudioChapterStructureEditor';
import { StudioCommandPalette, type StudioCommand } from './StudioCommandPalette';
import { StudioDraftStarter } from './StudioDraftStarter';
import { StudioParagraphAppender } from './StudioParagraphAppender';
import { NativeChapterPreview } from './NativeChapterPreview';
import { DiffViewer } from './DiffViewer';
import { PreflightPanel, type SavedPreflightReport } from './Preflight';
import { DraftSearch } from './DraftSearch';
import { buildStudioReaderSample } from '../core/studioReaderSample';
import type { DraftSearchTarget } from '../core/studioDraftSearch';
import type { BookAst } from '../types';

type ReaderSampleRequest = {
  title: string;
  json: string;
  current: () => boolean;
};

type StagedImport = { book: BookAst; origin: DraftImportOrigin; current: () => boolean };
type ImportConfirmation = { current: () => boolean };

function trimOutlineLabel(text: string) {
  let clipped = '';
  let count = 0;
  for (const char of text) {
    if (count++ === 80) return clipped + '…';
    clipped += char;
  }
  return clipped;
}

export function StudioMode() {
  const { mode, ast, original, options, setOptions, dirty, busy, setBusy, setError, loadAst, setReport, resetToOriginal, captureStudioBuild, beginStudioImport, commitOutlineEdit, commitChapterSplit, commitChapterMerge, commitChapterInsertion, undoChapterStructure } = useStudio();
  const [tab, setTab] = useState<'diff' | 'preflight'>('diff');
  const [buildGateReport, setBuildGateReport] = useState<SavedPreflightReport | null>(null);
  const [selectedChapter, setSelectedChapter] = useState<string | null>(null);
  const [structureCommand, setStructureCommand] = useState<ChapterStructureCommand | null>(null);
  const preflightTab = useRef<HTMLButtonElement>(null);
  const [explicitSampleSelection, setExplicitSampleSelection] = useState<{ source: BookAst; id: string; revision: number } | null>(null);
  const sampleSelectionRevision = useRef(0);
  const [readerSample, setReaderSample] = useState<ReaderSampleRequest | null>(null);
  const currentReaderSample = useRef<ReaderSampleRequest | null>(null);
  const sampleTrigger = useRef<HTMLButtonElement>(null);
  const sampleFocusReturn = useRef<{ button: HTMLButtonElement; current: () => boolean } | null>(null);
  const [readerSampleError, setReaderSampleError] = useState<string | null>(null);
  const [draftTarget, setDraftTarget] = useState<DraftSearchTarget | null>(null);
  const [path, setPath] = useState<string | null>(null);
  const [replacementOpen, setReplacementOpen] = useState(false);
  const [importConfirmation, setImportConfirmation] = useState<ImportConfirmation | null>(null);
  const pendingImportConfirmation = useRef<ImportConfirmation | null>(null);
  const [markdownImport, setMarkdownImport] = useState<StagedImport | null>(null);
  const pendingMarkdownImport = useRef<StagedImport | null>(null);
  const [exportReceipt, setExportReceipt] = useState<{ path: string; vertical: boolean } | null>(null);
  const [restoreRequest, setRestoreRequest] = useState<{
    ast: BookAst;
    original: BookAst;
    current: () => boolean;
  } | null>(null);
  const mounted = useRef(false);
  const building = useRef(false);
  const pendingImport = useRef<ReturnType<typeof beginStudioImport>>(null);
  const importPathRevision = useRef(0);
  const importPathInput = useRef<HTMLInputElement>(null);
  const latestAst = useRef(ast);
  const latestOptions = useRef(options);
  const latestMode = useRef(mode);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      currentReaderSample.current = null;
      sampleFocusReturn.current = null;
    };
  }, []);

  useLayoutEffect(() => {
    latestAst.current = ast;
    latestOptions.current = options;
    latestMode.current = mode;
  });

  useLayoutEffect(() => { setExportReceipt(null); }, [ast, options, mode]);
  useLayoutEffect(() => { setDraftTarget(null); }, [ast]);

  useLayoutEffect(() => { setRestoreRequest(null); }, [ast, original, options, mode]);

  useLayoutEffect(() => {
    closeReaderSample();
  }, [ast, mode, options]);

  useLayoutEffect(() => {
    setExplicitSampleSelection(selection => selection?.source === ast ? selection : null);
  }, [ast]);

  useLayoutEffect(() => {
    const pending = sampleFocusReturn.current;
    sampleFocusReturn.current = null;
    if (pending && pending.current() && pending.button === sampleTrigger.current &&
      pending.button.isConnected && !pending.button.disabled && document.activeElement === document.body) {
      pending.button.focus();
    }
  }, [readerSample]);

  function closeReaderSample() {
    sampleFocusReturn.current = null;
    currentReaderSample.current = null;
    setReaderSample(null);
    setReaderSampleError(null);
  }

  function cancelReaderSample(request: ReaderSampleRequest, returnFocus: boolean): boolean {
    if (currentReaderSample.current !== request) return false;
    closeReaderSample();
    const button = sampleTrigger.current;
    if (returnFocus && button && request.current()) sampleFocusReturn.current = { button, current: request.current };
    return true;
  }

  function selectChapterForSample(source: BookAst, id: string) {
    closeReaderSample();
    setExplicitSampleSelection({ source, id, revision: ++sampleSelectionRevision.current });
    setSelectedChapter(id);
  }

  function prepareReaderSample() {
    if (busy || !ast || !explicitReaderChapter || currentReaderSample.current ||
      !mounted.current || mode !== 'studio' || explicitSampleSelection?.revision !== sampleSelectionRevision.current) return;
    const current = captureStudioBuild();
    if (!current()) return;
    try {
      const request = { title: explicitReaderChapter.title,
        json: buildStudioReaderSample(ast, explicitReaderChapter.id), current };
      currentReaderSample.current = request;
      setReaderSampleError(null);
      setReaderSample(request);
    } catch (error) {
      setReaderSampleError(error instanceof Error ? error.message : '无法准备单章试读。');
    }
  }

  function downloadReaderSample(request: ReaderSampleRequest) {
    if (!mounted.current || currentReaderSample.current !== request || !request.current()) return;
    closeReaderSample();
    let url: string | undefined;
    const link = document.createElement('a');
    try {
      url = URL.createObjectURL(new Blob([request.json], { type: 'application/json;charset=utf-8' }));
      link.href = url;
      link.download = 'studio-reader-sample.json';
      document.body.append(link);
      link.click();
    } catch {
      setReaderSampleError('无法下载试读 JSON，请检查当前环境是否允许本地下载。');
    } finally {
      link.remove();
      if (url) {
        const localUrl = url;
        setTimeout(() => URL.revokeObjectURL(localUrl), 1000);
      }
    }
  }

  function requestRestore() {
    if (dirty && ast && original) {
      setRestoreRequest({ ast, original, current: captureStudioBuild() });
    }
  }

  function confirmRestore() {
    setRestoreRequest(null);
    if (mounted.current && dirty && restoreRequest?.ast === ast &&
      restoreRequest?.original === original && restoreRequest?.current()) {
      resetToOriginal();
    }
  }

  function finishMarkdownImport(staged: StagedImport, apply: boolean) {
    if (pendingMarkdownImport.current !== staged || (apply && busy)) return;
    pendingMarkdownImport.current = null;
    setMarkdownImport(null);
    if (apply && staged.current()) acceptImportedBook(staged.book, staged.origin);
  }

  function acceptImportedBook(book: BookAst, origin: DraftImportOrigin) {
    setReplacementOpen(false);
    loadAst(book, origin);
    setSelectedChapter(book.chapters[0]?.id ?? null);
  }

  const beginNativeStructure: BeginNativeStructure = childCurrent => {
    if (!mounted.current || busy || pendingImport.current || pendingMarkdownImport.current?.current() ||
      pendingImportConfirmation.current?.current()) return null;
    const request = beginStudioImport();
    if (!request) return null;
    pendingImport.current = request;
    const workspaceCurrent = captureStudioBuild();
    const revision = importPathRevision.current;
    const previewCurrent = () => mounted.current && childCurrent() && workspaceCurrent() && importPathRevision.current === revision;
    let staged: StagedImport | null = null;
    return {
      stage(book) {
        if (!previewCurrent() || pendingImport.current !== request || !request.current() ||
          book?.source_kind !== 'txt' || !Array.isArray(book.chapters) || !book.chapters.length) return false;
        staged = { book, origin: 'native-cleaned', current: previewCurrent };
        pendingMarkdownImport.current = staged;
        setMarkdownImport(staged);
        return true;
      },
      invalidate() {
        if (staged && pendingMarkdownImport.current === staged) {
          pendingMarkdownImport.current = null;
          if (mounted.current) setMarkdownImport(null);
        }
      },
      release() {
        if (pendingImport.current === request) pendingImport.current = null;
        request.release();
      },
    };
  };

  function clearImportConfirmation() {
    pendingImportConfirmation.current = null;
    setImportConfirmation(null);
  }

  function closeReplacement() {
    updateImportPath('');
    setReplacementOpen(false);
    const pending = pendingImport.current;
    pendingImport.current = null;
    pending?.release();
  }

  function requestImport(formCurrent: () => boolean) {
    if (!mounted.current || busy || pendingImport.current || pendingMarkdownImport.current?.current() ||
      pendingImportConfirmation.current?.current() || (replacementOpen && !formCurrent()) || (path !== null && !path.trim())) return;
    if (!dirty) {
      void handleIngest();
      return;
    }
    const workspaceCurrent = captureStudioBuild();
    const revision = importPathRevision.current;
    const confirmation = { current: () => mounted.current && workspaceCurrent() && importPathRevision.current === revision };
    pendingImportConfirmation.current = confirmation;
    setImportConfirmation(confirmation);
  }

  function confirmImport(confirmation: ImportConfirmation) {
    if (pendingImportConfirmation.current !== confirmation) return;
    clearImportConfirmation();
    if (confirmation.current()) void handleIngest();
  }

  function updateImportPath(next: string | null) {
    clearImportConfirmation();
    pendingMarkdownImport.current = null;
    setMarkdownImport(null);
    importPathRevision.current++;
    setPath(next);
  }

  async function handleIngest() {
    if (!mounted.current || busy || pendingImport.current || pendingMarkdownImport.current?.current() || (path !== null && !path.trim())) return;
    const request = beginStudioImport();
    if (!request) return;
    pendingImport.current = request;
    const revision = importPathRevision.current;
    const workspaceCurrent = captureStudioBuild();
    const previewCurrent = () => mounted.current && importPathRevision.current === revision && workspaceCurrent();
    const current = () => mounted.current && pendingImport.current === request &&
      importPathRevision.current === revision && request.current() && (!replacementOpen || workspaceCurrent());
    setError(null);
    try {
      const origin = path === null ? 'builtin' : isTauri() ? 'desktop-local' : 'browser-demo';
      const book = await api.ingestBook(path ?? BUILTIN_SAMPLE.source);
      if (!current()) return;
      const isExplicitTxt = path !== null && /\.txt(?![\s\S])/i.test(path.trim()) && book.source_kind === 'txt';
      if (book.source_kind === 'markdown' || book.source_kind === 'epub' || isExplicitTxt) {
        if (!previewCurrent()) return;
        const staged = { book, origin, current: previewCurrent } as const;
        pendingMarkdownImport.current = staged;
        setMarkdownImport(staged);
      } else {
        acceptImportedBook(book, origin);
      }
    } catch (e) {
      if (current()) {
        const reason = typeof e === 'string' ? e : e instanceof Error ? e.message : '';
        setError(`导入失败：${reason.trim() || '请检查文件路径和格式后重试。'}`);
      }
    } finally {
      if (pendingImport.current === request) {
        pendingImport.current = null;
        request.release();
      }
    }
  }

  async function handleBuild() {
    if (!ast || busy || building.current) return;
    const requestAst = ast;
    const requestOptions = options;
    const epubOptions = studioEpubOptions(requestOptions);
    const requestMode = mode;
    const studioBuildIsCurrent = captureStudioBuild();
    const isCurrent = () =>
      mounted.current &&
      latestAst.current === requestAst &&
      latestOptions.current === requestOptions &&
      latestMode.current === requestMode &&
      studioBuildIsCurrent();
    if (!isCurrent()) return;
    building.current = true;
    setBuildGateReport(null);
    setExportReceipt(null);
    setBusy(true);
    setError(null);
    try {
      // preflight 仅是生成前的阻断门，不代表发布批准；实际 build 发起后不提供取消保证。
      const checked = await api.preflight(requestAst, epubOptions);
      if (!isCurrent()) return;
      if (!checked.ready || checked.summary.errors !== 0) {
        setBuildGateReport({ report: checked, ast: requestAst, options: requestOptions, current: studioBuildIsCurrent });
        setTab('preflight');
        const blocker = checked.checks.find((check) => check.severity === 'error');
        setError(preflightBlockMessage(blocker), studioBuildIsCurrent);
        return;
      }
      const r = await api.buildFromAst(requestAst, epubOptions);
      if (!isCurrent()) return;
      setReport(r);
      if (typeof r.epub === 'string' && r.epub.trim()) setExportReceipt({ path: r.epub, vertical: !!epubOptions.vertical });
    } catch (e) {
      if (isCurrent()) {
        const reason = typeof e === 'string' ? e : e instanceof Error ? e.message : '';
        setError(`生成失败：${reason.trim() || '请检查当前书稿和导出选项后重试。'}`, studioBuildIsCurrent);
      }
    } finally {
      building.current = false;
      setBusy(false);
    }
  }

  function renderImportForm() {
    const formCurrent = captureStudioBuild();
    const staged = markdownImport?.current() ? markdownImport : null;
    const confirmation = importConfirmation?.current() ? importConfirmation : null;
    return <>
        <form className="abf-inline-form" onSubmit={event => { event.preventDefault(); requestImport(formCurrent); }}
          style={{ flexWrap: 'wrap' }}>
          <select aria-label="示例稿件" value={path === null ? 'sample' : 'path'}
            onChange={event => updateImportPath(event.target.value === 'sample' ? null : '')}>
            <option value="path">自定义路径</option>
            <option value="sample">{BUILTIN_SAMPLE.label}</option>
          </select>
          <input ref={importPathInput} type="text" className="abf-input" aria-label="本地稿件路径" placeholder="或输入绝对路径" value={path ?? ''}
            onChange={event => updateImportPath(event.target.value)} />
          {!staged && !confirmation && <button type="submit" className="abf-btn primary" disabled={busy || (path !== null && !path.trim())}>
            {busy ? '导入中…' : '导入稿件'}
          </button>}
        </form>
        {confirmation && <div role="group" aria-label="替换当前稿件确认">
          <p>仅在新稿件成功载入后替换当前稿件。届时未保存的修改会丢失，源文件不会被覆盖。</p>
          <button type="button" className="abf-btn" autoFocus onClick={clearImportConfirmation}>取消确认</button>
          <button type="button" className="abf-btn primary" disabled={busy}
            onClick={() => confirmImport(confirmation)}>确认导入</button>
        </div>}
        <StudioStrictUtf8Intake onReturnToImport={() => {
          if (busy || !mounted.current) return;
          updateImportPath('');
          importPathInput.current?.focus();
        }} />
        <StudioTextCleaningWorkbench fromImport beginNativeStructure={beginNativeStructure} entryLabel={staged?.book.source_kind === 'txt' ? '核对原始 TXT 后清洗' : '导入前清洗 TXT'} />
        {staged && <section aria-label={staged.origin === 'native-cleaned' ? '原生清洗稿章节预览' : staged.book.source_kind === 'epub' ? 'EPUB 导入预览' :
          staged.book.source_kind === 'txt' ? 'TXT 导入预览' : 'Markdown 目录预览'} style={{ overflowWrap: 'anywhere' }}>
          {staged.origin === 'native-cleaned' ? <>
            <h3>原生清洗稿章节预览</h3>
            <p>《{trimOutlineLabel(staged.book.title)}》，解析到 {staged.book.chapters.length} 章；源文件不会被覆盖。</p>
            {dirty && <p>应用后将替换当前稿件，未保存的修改会丢失。</p>}
            <ol>{staged.book.chapters.slice(0, 8).map((chapter, index) =>
              <li key={index}>{trimOutlineLabel(chapter.title)}</li>)}</ol>
            {staged.book.chapters.length > 8 && <p>仅显示前 8 章。</p>}
          </> : staged.book.source_kind === 'epub' ? <EpubImportDetails book={staged.book} /> :
            staged.book.source_kind === 'txt' ? <>
              <h3>TXT 导入预览</h3>
              <p>《{trimOutlineLabel(staged.book.title)}》，解析到 {staged.book.chapters.length} 章；未替换当前书稿。</p>
              <p>这是解析结果，不是原始 TXT。清洗时请另行选择原文件；清洗后将新 TXT 的实际路径填入导入框。</p>
            </> : <><h3>Markdown 目录预览 · 旧规则解析</h3>
          <p>《{trimOutlineLabel(staged.book.title)}》共 {staged.book.chapters.length} 章。请核对章节划分；应用后才会载入书稿。</p>
          <ol>{staged.book.chapters.slice(0, 8).map((chapter, index) =>
            <li key={index}>{trimOutlineLabel(chapter.title)}</li>)}</ol>
          {staged.book.chapters.length > 8 && <p>仅显示前 8 章。</p>}
          </>}
          <button type="button" className="abf-btn" onClick={() => finishMarkdownImport(staged, false)}>取消预览</button>
          <button type="button" className="abf-btn primary" disabled={busy}
            onClick={() => finishMarkdownImport(staged, true)}>应用已预览书稿</button>
        </section>}
        <p className="abf-hint">桌面版可读取本地 TXT、Markdown 或 EPUB 路径；网页演示不会读取本地文件。</p>
        <StudioSamplePracticeDownload />
    </>;
  }

  if (!ast || !original) {
    return (
      <div className="abf-panel abf-center">
        <h2>Studio 精编台</h2>
        <p className="abf-hint">先导入一份稿件，查看 AST 大纲、校对 Diff，并运行出版前体检。</p>
        {renderImportForm()}
        <StudioDraftStarter apply={book => acceptImportedBook(book, 'authored')} />
        <StudioOfflineRuleReview />
        <StudioCorrectionEvidence />
        <StudioGoldReviewPacket />
        <StudioAuthorStructureSkills />
        <StudioEditorialDesignGate />
        <StudioExplicitLayoutCandidate />
        <StudioLocalEpubSeries />
        <StudioFixedLayoutPlan />
        <PortableStudioDraft apply={book => acceptImportedBook(book, 'portable')} />
      </div>
    );
  }

  const chapter = ast.chapters.find((c) => c.id === selectedChapter) ?? ast.chapters[0];
  const commands: StudioCommand[] = [{ id: 'preflight', label: '打开出版前体检', keywords: 'preflight 检查 导出', run: () => {
    setTab('preflight'); preflightTab.current?.focus();
  } }];
  const commandChapter = chapter && chapter.id.trim() && uniqueChapterIndex(ast, chapter.id) >= 0 ? chapter : null;
  if (!busy && commandChapter) {
    const request = (kind: ChapterStructureCommand['kind']) => setStructureCommand({
      kind, source: ast, chapter: commandChapter, current: captureStudioBuild(),
    });
    commands.push({ id: 'chapter-insert', label: '在当前章后插入章节', keywords: 'chapter insert 新增 空白章',
      run: () => request('insert') });
    if (commandChapter.blocks.length > 1)
      commands.push({ id: 'chapter-split', label: '打开拆章表单', keywords: 'chapter split 拆分',
        run: () => request('split') });
    if (ast.chapters.indexOf(commandChapter) < ast.chapters.length - 1)
      commands.push({ id: 'chapter-merge', label: '预览与下一章合并', keywords: 'chapter merge 合章',
        run: () => request('merge') });
  }
  const originalIndex = chapter ? uniqueChapterIndex(original, chapter.id) : -1;
  const invalidDiffChapter = chapter && (!chapter.id.trim() || uniqueChapterIndex(ast, chapter.id) < 0 ||
    (originalIndex < 0 && original.chapters.some(candidate => candidate.id === chapter.id)));
  let explicitReaderChapter: BookAst['chapters'][number] | undefined;
  if (explicitSampleSelection?.source === ast && explicitSampleSelection.id.trim()) {
    for (const candidate of ast.chapters) {
      if (candidate.id !== explicitSampleSelection.id) continue;
      if (explicitReaderChapter) {
        explicitReaderChapter = undefined;
        break;
      }
      explicitReaderChapter = candidate;
    }
  }

  return (
    <div className="abf-studio">
      <div className="abf-studio-toolbar">
        <label>EPUB 排版方向
          <select aria-label="EPUB 排版方向" value={options.vertical ? 'vertical' : 'horizontal'}
            onChange={event => setOptions({ vertical: event.target.value === 'vertical' })}>
            <option value="horizontal">横排</option>
            <option value="vertical">竖排</option>
          </select>
        </label>
        <span className="abf-book-title">《{ast.title}》</span>
        <span className="abf-muted">
          {ast.chapters.length} 章 / {ast.total_blocks} 块 / {ast.word_count} 字
        </span>
        {dirty && <span className="abf-badge warn">未保存编辑</span>}
        <span className="abf-spacer" />
        {!replacementOpen && <button type="button" className="abf-btn" disabled={busy}
          onClick={() => { updateImportPath(''); setReplacementOpen(true); }}>更换稿件</button>}
        {dirty && !restoreRequest && <button className="abf-btn" onClick={requestRestore}>还原原文</button>}
        <button className="abf-btn primary" onClick={handleBuild} disabled={busy}>
          {busy ? '生成中…' : '生成 EPUB'}
        </button>
      </div>

      {replacementOpen && <section className="abf-panel" aria-label="更换稿件">
        <button type="button" className="abf-btn" onClick={closeReplacement}>关闭更换</button>
        {renderImportForm()}
      </section>}

      {dirty && restoreRequest?.ast === ast && restoreRequest.original === original && (
        <div className="abf-inline-form" role="group" aria-label="还原原文确认">
          <span>还原后将放弃此书稿的全部未保存修改。</span>
          <button type="button" className="abf-btn" autoFocus onClick={() => setRestoreRequest(null)}>取消</button>
          <button type="button" className="abf-btn" onClick={confirmRestore}>确认还原</button>
        </div>
      )}

      <div className="abf-inline-form">
        <button type="button" className="abf-btn"
          ref={sampleTrigger}
          onClick={prepareReaderSample} disabled={busy || !explicitReaderChapter || !!readerSample}>
          准备单章试读
        </button>
        {!explicitReaderChapter && <span className="abf-hint">请先在大纲或搜索结果中明确选择一章。</span>}
      </div>
      {readerSample && (
        <div className="abf-inline-form" role="group" aria-label="单章试读确认" style={{ flexWrap: 'wrap', overflowWrap: 'anywhere' }}
          onKeyDown={event => {
            if (event.key !== 'Escape' || event.defaultPrevented || event.nativeEvent.isComposing ||
              !event.currentTarget.contains(document.activeElement) || !cancelReaderSample(readerSample, true)) return;
            event.preventDefault();
            event.stopPropagation();
          }}>
          <span>章节：{readerSample.title}。文件包含书名、署名、章名和所选章节的完整正文。</span>
          <span>不带其他章节、单独的批注或源文件路径字段。正文中原有的个人信息不会被清除。</span>
          <span>只下载本地网页试读 JSON，不生成 EPUB、不上传，也不提供访问控制。</span>
          <button type="button" className="abf-btn" autoFocus
            onClick={event => cancelReaderSample(readerSample, event.currentTarget === document.activeElement)}>取消试读</button>
          <button type="button" className="abf-btn" onClick={() => downloadReaderSample(readerSample)}>下载试读 JSON</button>
        </div>
      )}
      {readerSampleError && <p className="abf-hint" role="alert">{readerSampleError}</p>}
      <StudioCommandPalette commands={commands} />
      <StudioImportProvenance />
      <BookMetadataEditor source={ast} />
      <StudioPublicEditionHistory />
      <StudioExerciseEdition />
      {!replacementOpen && <StudioTextCleaningWorkbench />}
      <StudioPublicEpubSample />
      <StudioOfflineRuleReview />
      <StudioCorrectionEvidence />
      <StudioGoldReviewPacket />
      <StudioAuthorStructureSkills />
      <StudioEditorialDesignGate />
      <StudioFontIntakeReview />
      <StudioExplicitLayoutCandidate />
      <StudioLocalEpubSeries />
      <StudioFixedLayoutPlan />
      <StudioDraftStarter apply={book => acceptImportedBook(book, 'authored')} />
      <PortableStudioDraft apply={book => acceptImportedBook(book, 'portable')} />

      {exportReceipt && (
        <output className="abf-hint abf-studio-export-receipt" style={{ display: 'block', overflowWrap: 'anywhere' }}>
          本次 EPUB 导出路径：<code>{exportReceipt.path}</code> · {'导出设置：'}{exportReceipt.vertical ? '竖排' : '横排'}
          <small style={{ display: 'block' }}>导出不代表获准出版。本次未执行 EPUBCheck、阅读器实机或印刷验证。</small>
        </output>
      )}

      <div className="abf-studio-body">
        <aside className="abf-col outline">
          <div className="abf-col-head">AST 大纲树</div>
          <DraftSearch source={ast} captureRevision={captureStudioBuild} onSelect={target => {
            if (!mounted.current || latestAst.current !== target.source || !target.current()) return;
            selectChapterForSample(ast, target.chapterId);
            setDraftTarget(target);
          }} />
          <StudioChapterStructureEditor source={ast} chapter={chapter} command={structureCommand} commitChapterSplit={commitChapterSplit}
            commitChapterMerge={commitChapterMerge} commitChapterInsertion={commitChapterInsertion}
            undoChapterStructure={undoChapterStructure} onSelectChapter={id => { setDraftTarget(null); setSelectedChapter(id); }} />
          <StudioParagraphAppender source={ast} chapter={chapter} />
          <StudioAuthoredSidenote source={ast} chapter={chapter} />
          <StudioAuthoredGlossary ast={ast} />
          <StudioAuthoredBibliography ast={ast} />
          <StudioAuthoredCodeExample />
          <StudioAuthoredResearchFolio ast={ast} />
          <StudioAuthoredCastfolio ast={ast} />
          <StudioIllustratedLesson ast={ast} chapter={chapter} />
          <StudioChapterOpeners ast={ast} />
          <StudioChapterArtStack ast={ast} />
          <StudioAuthoredComposition source={ast} />
          <StudioChapterWatermarks source={ast} />
          <StudioChapterBatchMove source={ast} />
          <OutlineTree selectedId={chapter?.id ?? null} onSelect={id => {
            setDraftTarget(null);
            selectChapterForSample(ast, id);
          }} />
        </aside>

        <section className="abf-col preview">
          <div className="abf-col-head">多端仿真预览</div>
          <PreviewPane selectedChapter={chapter} draftTarget={draftTarget} />
          <NativeChapterPreview chapter={chapter} />
        </section>

        <aside className="abf-col inspector">
          <div className="abf-tabs" role="tablist">
            <button role="tab" aria-selected={tab === 'diff'} className={tab === 'diff' ? 'active' : ''} onClick={() => setTab('diff')}>
              Diff 审校
            </button>
            <button role="tab" ref={preflightTab} aria-selected={tab === 'preflight'} className={tab === 'preflight' ? 'active' : ''} onClick={() => setTab('preflight')}>
              Preflight 体检
            </button>
          </div>
          <div className="abf-col-body">
            {tab === 'diff' ? (
              invalidDiffChapter ? (
                <p className="abf-hint" role="status">无法对照：章节标识缺失或在当前稿、原稿中重复。请选其他章节。</p>
              ) : (
                <DiffViewer
                    chapter={chapter}
                    originalChapter={original.chapters[originalIndex] ?? null}
                    punctuationEditor={{ ast, captureRevision: captureStudioBuild, commit: commitOutlineEdit }}
                  />
              )
            ) : (
              <PreflightPanel buildGateReport={buildGateReport} onLocateBlock={target => {
                if (target.source !== latestAst.current || !target.current() ||
                  uniqueChapterIndex(target.source, target.chapterId) < 0) return;
                setSelectedChapter(target.chapterId);
                setDraftTarget(target);
              }} onLocateChapter={(source, id) => {
                if (source !== latestAst.current || uniqueChapterIndex(source, id) < 0) return;
                setDraftTarget(null);
                setSelectedChapter(id);
              }} />
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}

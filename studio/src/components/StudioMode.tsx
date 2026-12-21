import { useLayoutEffect, useRef, useState } from 'react';
import { api } from '../ipc';
import { preflightBlockMessage, studioEpubOptions } from '../core/preflight';
import { uniqueChapterIndex, useStudio } from '../state/store';
import { SAMPLE_FILES } from '../samples';
import { OutlineTree } from './OutlineTree';
import { PreviewPane } from './PreviewPane';
import { DiffViewer } from './DiffViewer';
import { PreflightPanel } from './Preflight';
import { DraftSearch } from './DraftSearch';
import { buildStudioReaderSample } from '../core/studioReaderSample';
import type { DraftSearchTarget } from '../core/studioDraftSearch';
import type { BookAst } from '../types';

type ReaderSampleRequest = {
  title: string;
  json: string;
  current: () => boolean;
};

type MarkdownImport = { book: BookAst; current: () => boolean };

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
  const { mode, ast, original, options, dirty, busy, setBusy, setError, loadAst, setReport, resetToOriginal, captureStudioBuild, beginStudioImport, commitOutlineEdit } = useStudio();
  const [tab, setTab] = useState<'diff' | 'preflight'>('diff');
  const [selectedChapter, setSelectedChapter] = useState<string | null>(null);
  const [explicitSampleSelection, setExplicitSampleSelection] = useState<{ source: BookAst; id: string; revision: number } | null>(null);
  const sampleSelectionRevision = useRef(0);
  const [readerSample, setReaderSample] = useState<ReaderSampleRequest | null>(null);
  const currentReaderSample = useRef<ReaderSampleRequest | null>(null);
  const sampleTrigger = useRef<HTMLButtonElement>(null);
  const sampleFocusReturn = useRef<{ button: HTMLButtonElement; current: () => boolean } | null>(null);
  const [readerSampleError, setReaderSampleError] = useState<string | null>(null);
  const [draftTarget, setDraftTarget] = useState<DraftSearchTarget | null>(null);
  const [path, setPath] = useState(SAMPLE_FILES[0].path);
  const [markdownImport, setMarkdownImport] = useState<MarkdownImport | null>(null);
  const pendingMarkdownImport = useRef<MarkdownImport | null>(null);
  const [exportPath, setExportPath] = useState<string | null>(null);
  const [restoreRequest, setRestoreRequest] = useState<{
    ast: BookAst;
    original: BookAst;
    current: () => boolean;
  } | null>(null);
  const mounted = useRef(false);
  const building = useRef(false);
  const pendingImport = useRef<ReturnType<typeof beginStudioImport>>(null);
  const importPathRevision = useRef(0);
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

  useLayoutEffect(() => { setExportPath(null); }, [ast, options, mode]);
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

  function finishMarkdownImport(staged: MarkdownImport, apply: boolean) {
    if (pendingMarkdownImport.current !== staged || (apply && busy)) return;
    pendingMarkdownImport.current = null;
    setMarkdownImport(null);
    if (apply && staged.current()) acceptImportedBook(staged.book);
  }

  function acceptImportedBook(book: BookAst) {
    loadAst(book);
    setSelectedChapter(book.chapters[0]?.id ?? null);
  }

  function updateImportPath(next: string) {
    pendingMarkdownImport.current = null;
    setMarkdownImport(null);
    importPathRevision.current++;
    setPath(next);
  }

  async function handleIngest() {
    if (!mounted.current || busy || pendingImport.current || pendingMarkdownImport.current?.current() || !path.trim()) return;
    const request = beginStudioImport();
    if (!request) return;
    pendingImport.current = request;
    const revision = importPathRevision.current;
    const workspaceCurrent = captureStudioBuild();
    const previewCurrent = () => mounted.current && importPathRevision.current === revision && workspaceCurrent();
    const current = () => mounted.current && pendingImport.current === request &&
      importPathRevision.current === revision && request.current();
    setError(null);
    try {
      const book = await api.ingestBook(path);
      if (!current()) return;
      if (book.source_kind === 'markdown') {
        if (!previewCurrent()) return;
        const staged = { book, current: previewCurrent };
        pendingMarkdownImport.current = staged;
        setMarkdownImport(staged);
      } else {
        acceptImportedBook(book);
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
    setExportPath(null);
    setBusy(true);
    setError(null);
    try {
      // preflight 仅是生成前的阻断门，不代表发布批准；实际 build 发起后不提供取消保证。
      const checked = await api.preflight(requestAst, epubOptions);
      if (!isCurrent()) return;
      if (!checked.ready || checked.summary.errors !== 0) {
        const blocker = checked.checks.find((check) => check.severity === 'error');
        setError(preflightBlockMessage(blocker), studioBuildIsCurrent);
        return;
      }
      const r = await api.buildFromAst(requestAst, epubOptions);
      if (!isCurrent()) return;
      setReport(r);
      if (typeof r.epub === 'string' && r.epub.trim()) setExportPath(r.epub);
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

  if (!ast || !original) {
    const staged = markdownImport?.current() ? markdownImport : null;
    return (
      <div className="abf-panel abf-center">
        <h2>Studio 工作台</h2>
        <p className="abf-hint">先导入一本书稿，进入 AST 大纲树、校对 Diff 与出版前体检。</p>
        <form className="abf-inline-form" onSubmit={event => { event.preventDefault(); void handleIngest(); }}
          style={{ flexWrap: 'wrap' }}>
          <select aria-label="示例稿件" value={SAMPLE_FILES.some(sample => sample.path === path) ? path : ''}
            onChange={event => updateImportPath(event.target.value)}>
            <option value="" disabled>自定义路径</option>
            {SAMPLE_FILES.map((f) => (
              <option key={f.path} value={f.path}>{f.label}</option>
            ))}
          </select>
          <input type="text" className="abf-input" aria-label="本地稿件路径" value={path}
            onChange={event => updateImportPath(event.target.value)} />
          {!staged && <button type="submit" className="abf-btn primary" disabled={busy || !path.trim()}>
            {busy ? '导入中…' : '导入稿件'}
          </button>}
        </form>
        {staged && <section aria-label="Markdown 目录预览" style={{ overflowWrap: 'anywhere' }}>
          <h3>Markdown 目录预览 · 旧规则解析</h3>
          <p>《{trimOutlineLabel(staged.book.title)}》共 {staged.book.chapters.length} 章。请核对章节划分；应用后才会载入书稿。</p>
          <ol>{staged.book.chapters.slice(0, 8).map((chapter, index) =>
            <li key={index}>{trimOutlineLabel(chapter.title)}</li>)}</ol>
          {staged.book.chapters.length > 8 && <p>仅显示前 8 章。</p>}
          <button type="button" className="abf-btn" onClick={() => finishMarkdownImport(staged, false)}>取消预览</button>
          <button type="button" className="abf-btn primary" disabled={busy}
            onClick={() => finishMarkdownImport(staged, true)}>应用已预览书稿</button>
        </section>}
        <p className="abf-hint">桌面版可读取本地 TXT、Markdown 或 EPUB 路径；网页演示不会读取本地文件。</p>
      </div>
    );
  }

  const chapter = ast.chapters.find((c) => c.id === selectedChapter) ?? ast.chapters[0];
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
        <span className="abf-book-title">《{ast.title}》</span>
        <span className="abf-muted">
          {ast.chapters.length} 章 / {ast.total_blocks} 块 / {ast.word_count} 字
        </span>
        {dirty && <span className="abf-badge warn">未保存编辑</span>}
        <span className="abf-spacer" />
        {dirty && !restoreRequest && <button className="abf-btn" onClick={requestRestore}>还原原文</button>}
        <button className="abf-btn primary" onClick={handleBuild} disabled={busy}>
          {busy ? '生成中…' : '生成 EPUB'}
        </button>
      </div>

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

      {exportPath && (
        <output className="abf-hint abf-studio-export-receipt" style={{ display: 'block', overflowWrap: 'anywhere' }}>
          本次 EPUB 导出路径：<code>{exportPath}</code>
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
          <OutlineTree selectedId={chapter?.id ?? null} onSelect={id => {
            setDraftTarget(null);
            selectChapterForSample(ast, id);
          }} />
        </aside>

        <section className="abf-col preview">
          <div className="abf-col-head">多端仿真预览</div>
          <PreviewPane selectedChapter={chapter} draftTarget={draftTarget} />
        </section>

        <aside className="abf-col inspector">
          <div className="abf-tabs" role="tablist">
            <button role="tab" aria-selected={tab === 'diff'} className={tab === 'diff' ? 'active' : ''} onClick={() => setTab('diff')}>
              Diff 审校
            </button>
            <button role="tab" aria-selected={tab === 'preflight'} className={tab === 'preflight' ? 'active' : ''} onClick={() => setTab('preflight')}>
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
              <PreflightPanel />
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}

import { useState } from 'react';
import { api } from '../ipc';
import { useStudio } from '../state/store';
import { SAMPLE_FILES } from '../samples';
import { OutlineTree } from './OutlineTree';
import { PreviewPane } from './PreviewPane';
import { DiffViewer } from './DiffViewer';
import { PreflightPanel } from './Preflight';
import { ProofConsole } from './ProofConsole';
import { SearchPanel } from './SearchPanel';

export function StudioMode() {
  const { ast, original, options, dirty, busy, setBusy, setError, loadAst, setReport, resetToOriginal } = useStudio();
  const [tab, setTab] = useState<'proof' | 'diff' | 'search' | 'preflight'>('proof');
  const [selectedChapter, setSelectedChapter] = useState<string | null>(null);
  const [path, setPath] = useState(SAMPLE_FILES[0].path);

  async function handleIngest() {
    setBusy(true);
    setError(null);
    try {
      const book = await api.ingestBook(path);
      loadAst(book);
      setSelectedChapter(book.chapters[0]?.id ?? null);
    } catch (e) {
      setError(`导入失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleBuild() {
    if (!ast) return;
    setBusy(true);
    setError(null);
    try {
      const r = await api.buildFromAst(ast, options);
      setReport(r);
    } catch (e) {
      setError(`生成失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }

  if (!ast || !original) {
    return (
      <div className="abf-panel abf-center">
        <h2>Studio 工作台</h2>
        <p className="abf-hint">先导入一本书稿，进入 AST 大纲树、校对 Diff 与出版前体检。</p>
        <div className="abf-inline-form">
          <select value={path} onChange={(e) => setPath(e.target.value)}>
            {SAMPLE_FILES.map((f) => (
              <option key={f.path} value={f.path}>{f.label}</option>
            ))}
          </select>
          <button className="abf-btn primary" onClick={handleIngest} disabled={busy}>
            {busy ? '导入中…' : '导入书稿'}
          </button>
        </div>
      </div>
    );
  }

  const chapter = ast.chapters.find((c) => c.id === selectedChapter) ?? ast.chapters[0];

  return (
    <div className="abf-studio">
      <div className="abf-studio-toolbar">
        <span className="abf-book-title">《{ast.title}》</span>
        <span className="abf-muted">
          {ast.chapters.length} 章 / {ast.total_blocks} 块 / {ast.word_count} 字
        </span>
        {dirty && <span className="abf-badge warn">未保存编辑</span>}
        <span className="abf-spacer" />
        {dirty && <button className="abf-btn" onClick={resetToOriginal}>还原原文</button>}
        <button className="abf-btn primary" onClick={handleBuild} disabled={busy}>
          {busy ? '生成中…' : '生成 EPUB'}
        </button>
      </div>

      <div className="abf-studio-body">
        <aside className="abf-col outline">
          <div className="abf-col-head">AST 大纲树</div>
          <OutlineTree selectedId={chapter?.id ?? null} onSelect={setSelectedChapter} />
        </aside>

        <section className="abf-col preview">
          <div className="abf-col-head">多端仿真预览</div>
          <PreviewPane />
        </section>

        <aside className="abf-col inspector">
          <div className="abf-tabs" role="tablist">
            <button role="tab" aria-selected={tab === 'proof'} className={tab === 'proof' ? 'active' : ''} onClick={() => setTab('proof')}>
              精校台
            </button>
            <button role="tab" aria-selected={tab === 'diff'} className={tab === 'diff' ? 'active' : ''} onClick={() => setTab('diff')}>
              Diff 对照
            </button>
            <button role="tab" aria-selected={tab === 'search'} className={tab === 'search' ? 'active' : ''} onClick={() => setTab('search')}>
              检索替换
            </button>
            <button role="tab" aria-selected={tab === 'preflight'} className={tab === 'preflight' ? 'active' : ''} onClick={() => setTab('preflight')}>
              Preflight
            </button>
          </div>
          <div className="abf-col-body">
            {tab === 'proof' ? (
              <ProofConsole />
            ) : tab === 'diff' ? (
              <DiffViewer chapter={chapter} originalChapter={original.chapters.find((c) => c.id === chapter?.id) ?? null} />
            ) : tab === 'search' ? (
              <SearchPanel />
            ) : (
              <PreflightPanel />
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}

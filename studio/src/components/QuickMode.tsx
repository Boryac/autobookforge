import { useId, useLayoutEffect, useRef, useState } from 'react';
import { api, isTauri } from '../ipc';
import { preflightBlockMessage } from '../core/preflight';
import { useStudio, type DraftImportOrigin } from '../state/store';
import { BUILTIN_SAMPLE } from '../samples';
import { StudioSamplePracticeDownload } from './StudioSamplePracticeDownload';
import { EpubImportDetails } from './EpubImportDetails';
import type { AssetsReportDto, BookAst, BuildReportDto } from '../types';

const PRESETS = [
  { id: 'simple', label: '简洁', desc: '无衬线 · 现代阅读' },
  { id: 'literary', label: '文学', desc: '衬线 · 雅致留白' },
  { id: 'business', label: '商务', desc: '紧凑 · 信息密集' },
  { id: 'classic', label: '古典', desc: '衬线 · 暖纸色' },
];

const PALETTES = ['墨黑金', '靛蓝', '赭石', '松绿', '玄夜', '青紫'];
const GENRES = ['仙侠', '言情', '悬疑', '诗词', '商务'];
const TIERS = [
  { id: 'L0', label: 'L0 程序化', note: '零成本 / 全程序生成' },
  { id: 'L1', label: 'L1 CC0 典藏', note: '博物馆 CC0 / 零成本' },
  { id: 'L2', label: 'L2 AI 生成', note: '成本最高 / 需端侧模型(M3)' },
];

type MarkdownPreview = { book: BookAst; origin: DraftImportOrigin; current: () => boolean };
const PREVIEW_TITLE_LIMIT = 80;
const PREVIEW_CHAPTER_LIMIT = 8;

function clipPreviewTitle(title: string) {
  let clipped = '';
  let count = 0;
  for (const char of title) {
    if (count === PREVIEW_TITLE_LIMIT) return clipped + '…';
    clipped += char;
    count++;
  }
  return clipped;
}

export function QuickMode() {
  const { ast, dirty, mode, options, setOptions, loadAst, captureQuickImport, captureQuickBuild, setReport, report, busy, setBusy, setError } = useStudio();
  const [step, setStep] = useState(0);
  const formatReason = useId();
  const hasOutputFormat = options.formats.includes('epub') || options.formats.includes('pdf');
  const renderedBuildIsCurrent = captureQuickBuild();
  const [path, setPath] = useState<string | null>(null);
  const [assets, setAssets] = useState<AssetsReportDto | null | undefined>(null);
  const estimateRevision = useRef(0);
  const mounted = useRef(false);
  const [confirmImport, setConfirmImport] = useState<{ revision: number; current: () => boolean } | null>(null);
  const [markdownPreview, setMarkdownPreview] = useState<MarkdownPreview | null>(null);
  const pendingMarkdown = useRef<MarkdownPreview | null>(null);
  const importing = useRef(false);
  const generating = useRef(false);
  const pathRevision = useRef(0);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      pendingMarkdown.current = null;
    };
  }, []);

  useLayoutEffect(() => {
    setConfirmImport(null);
    pendingMarkdown.current = null;
    setMarkdownPreview(null);
  }, [ast, mode]);

  useLayoutEffect(() => { setAssets(null); }, [ast, options, mode]);

  function clearBuildReceipt() {
    estimateRevision.current++;
    setAssets(null);
    setReport(null);
  }

  function clearMarkdownPreview() {
    pendingMarkdown.current = null;
    setMarkdownPreview(null);
  }

  function applyMarkdownPreview() {
    if (busy) return;
    const staged = pendingMarkdown.current;
    clearMarkdownPreview();
    if (!staged?.current()) return;
    loadAst(staged.book, staged.origin);
    setStep(1);
  }

  function requestImport() {
    if (importing.current || busy || (path !== null && !path.trim())) return;
    clearMarkdownPreview();
    if (!dirty) {
      void handleImport();
      return;
    }
    setConfirmImport({ revision: pathRevision.current, current: captureQuickImport() });
  }

  function acceptImport() {
    setConfirmImport(null);
    if (confirmImport?.revision === pathRevision.current && confirmImport.current()) {
      void handleImport();
    }
  }

  function updatePath(next: string | null) {
    pathRevision.current++;
    setPath(next);
    setConfirmImport(null);
    clearMarkdownPreview();
  }

  async function handleImport() {
    if (importing.current || busy || (path !== null && !path.trim())) return;
    const workspaceIsCurrent = captureQuickImport();
    const selectedPath = pathRevision.current;
    const current = () => mounted.current && pathRevision.current === selectedPath && workspaceIsCurrent();
    if (!current()) return;
    importing.current = true;
    setBusy(true);
    setError(null);
    try {
      const origin = path === null ? 'builtin' : isTauri() ? 'desktop-local' : 'browser-demo';
      const book = await api.ingestBook(path ?? BUILTIN_SAMPLE.source);
      if (!current()) return;
      if (book.source_kind === 'markdown' || book.source_kind === 'epub') {
        const staged = { book, origin, current } as const;
        pendingMarkdown.current = staged;
        setMarkdownPreview(staged);
        return;
      }
      loadAst(book, origin);
      setStep(1);
    } catch (e) {
      if (current()) {
        const reason = typeof e === 'string' ? e : e instanceof Error ? e.message : '';
        setError(`导入失败：${reason.trim() || '请检查文件路径和格式后重试。'}`);
      }
    } finally {
      importing.current = false;
      setBusy(false);
    }
  }

  async function handleGenerate() {
    if (!ast || busy || generating.current || !hasOutputFormat) return;
    const current = () => mounted.current && renderedBuildIsCurrent();
    if (!current()) return;
    generating.current = true;
    const revision = ++estimateRevision.current;
    setBusy(true);
    setError(null);
    let stage: '预检' | '生成' = '预检';
    try {
      const checked = await api.preflight(ast, options);
      if (!current()) return;
      if (!checked.ready || checked.summary.errors !== 0) {
        const reason = checked.checks.find(check => check.severity === 'error');
        setError(preflightBlockMessage(reason), renderedBuildIsCurrent);
        return;
      }
      stage = '生成';
      const build = api.buildFromAst(ast, options);
      const { cost_tier, commercial } = options;
      const chapters = ast.chapters.length;
      // Settle the advisory's rejection even if the build is no longer current.
      const estimate = Promise.resolve().then(() => api.planAssets(cost_tier, chapters, commercial)).catch(() => null);
      const r = await build;
      if (!current()) return;
      setReport(r);
      setAssets(undefined);
      setStep(2);
      void estimate.then(result => {
        if (current() && estimateRevision.current === revision) setAssets(result);
      });
    } catch (e) {
      if (current()) {
        const reason = typeof e === 'string' ? e : e instanceof Error ? e.message : '';
        setError(`${stage}失败：${reason.trim() || '请检查当前书稿和导出选项后重试。'}`, renderedBuildIsCurrent);
      }
    } finally {
      generating.current = false;
      setBusy(false);
    }
  }

  const steps = ['选书 / 导入', '风格选择', '生成输出'];

  return (
    <div className="abf-quick">
      <ol className="abf-stepper">
        {steps.map((s, i) => (
          <li key={s} className={i === step ? 'active' : i < step ? 'done' : ''}>
            <span className="dot">{i < step ? '✓' : i + 1}</span>
            <span>{s}</span>
          </li>
        ))}
      </ol>

      {step === 0 && (
        <section className="abf-panel">
          <h2>选择书稿</h2>
          <p className="abf-hint">选择示例或输入文件路径。支持 TXT / Markdown / EPUB，自动探测编码并重建自然段。</p>
          <div className="abf-filelist">
            <label className={`abf-fileitem ${path === null ? 'selected' : ''}`}>
              <input type="radio" name="file" checked={path === null} onChange={() => updatePath(null)} />
              <span className="fi-label">{BUILTIN_SAMPLE.label}</span>
            </label>
          </div>
        <StudioSamplePracticeDownload />
          <input
            className="abf-input"
            value={path ?? ''}
            onChange={(e) => updatePath(e.target.value)}
            placeholder="或输入绝对路径，如 C:/books/某书.txt"
          />
          {confirmImport ? (
            <div className="abf-inline-form" role="group" aria-label="替换当前书稿确认">
              <span>导入成功后会替换当前书稿，未保存的修改将丢弃。不会改写源文件。</span>
              <button type="button" className="abf-btn" autoFocus onClick={() => setConfirmImport(null)}>取消</button>
              <button type="button" className="abf-btn" disabled={busy} onClick={acceptImport}>确认导入</button>
            </div>
          ) : markdownPreview ? (
            <section aria-label={markdownPreview.book.source_kind === 'epub' ? 'EPUB 导入预览' : 'Markdown 目录预览'}>
              {markdownPreview.book.source_kind === 'epub' ? <EpubImportDetails book={markdownPreview.book} /> : <><h3>Markdown 目录预览 · 旧规则解析</h3>
              <p className="abf-hint">
                《{clipPreviewTitle(markdownPreview.book.title)}》· {markdownPreview.book.chapters.length} 章。仅供检查目录，不会纠正标题层级；应用后才会替换当前书稿。
              </p>
              <ol>
                {markdownPreview.book.chapters.slice(0, PREVIEW_CHAPTER_LIMIT).map((chapter, index) => (
                  <li key={index}>{clipPreviewTitle(chapter.title)}</li>
                ))}
              </ol>
              {markdownPreview.book.chapters.length > PREVIEW_CHAPTER_LIMIT && (
                <p className="abf-hint">仅显示前 {PREVIEW_CHAPTER_LIMIT} 章。</p>
              )}
              </>}
              <div className="abf-actions">
                <button type="button" className="abf-btn" onClick={clearMarkdownPreview}>取消预览</button>
                <button type="button" className="abf-btn primary" disabled={busy} onClick={applyMarkdownPreview}>应用已预览书稿</button>
              </div>
            </section>
          ) : (
            <div className="abf-actions">
              <button className="abf-btn primary" onClick={requestImport} disabled={busy || (path !== null && !path.trim())}>
                {busy ? '导入中…' : '导入并解析'}
              </button>
            </div>
          )}
        </section>
      )}

      {step === 1 && ast && (
        <section className="abf-panel">
          <h2>风格选择</h2>
          <p className="abf-hint">
            已解析《{ast.title}》· {ast.chapters.length} 章 / {ast.word_count} 字
            {ast.source_encoding ? ` · ${ast.source_encoding}` : ''}
          </p>

          <div className="abf-field">
            <label>排版预设</label>
            <div className="abf-grid4">
              {PRESETS.map((p) => (
                <button
                  key={p.id}
                  className={`abf-card ${options.preset === p.id ? 'active' : ''}`}
                  onClick={() => setOptions({ preset: p.id })}
                >
                  <strong>{p.label}</strong>
                  <span>{p.desc}</span>
                </button>
              ))}
            </div>
          </div>

          <div className="abf-field">
            <label>封面配色</label>
            <div className="abf-swatches">
              {PALETTES.map((name, i) => (
                <button
                  key={name}
                  className={`abf-swatch p${i} ${options.palette === i ? 'active' : ''}`}
                  onClick={() => setOptions({ palette: i })}
                  title={name}
                >
                  <span>{name}</span>
                </button>
              ))}
            </div>
          </div>

          <div className="abf-row">
            <div className="abf-field">
              <label>正文字号 {options.base_font_size ?? 16}px</label>
              <input
                type="range"
                min={12}
                max={24}
                value={options.base_font_size ?? 16}
                onChange={(e) => setOptions({ base_font_size: Number(e.target.value) })}
              />
            </div>
            <div className="abf-field">
              <label>美术指导题材</label>
              <select
                value={options.art_direction ?? ''}
                onChange={(e) => setOptions({ art_direction: e.target.value || null })}
              >
                <option value="">自动</option>
                {GENRES.map((g) => (
                  <option key={g} value={g}>{g}</option>
                ))}
              </select>
            </div>
          </div>

          <div className="abf-field">
            <label>视觉成本档位</label>
            <div className="abf-grid3">
              {TIERS.map((t) => (
                <button
                  key={t.id}
                  className={`abf-card ${options.cost_tier === t.id ? 'active' : ''} ${t.id === 'L2' ? 'muted' : ''}`}
                  onClick={() => setOptions({ cost_tier: t.id })}
                >
                  <strong>{t.label}</strong>
                  <span>{t.note}</span>
                </button>
              ))}
            </div>
          </div>

          <div className="abf-actions">
            <button className="abf-btn" onClick={() => setStep(0)}>上一步</button>
            <button className="abf-btn primary" onClick={() => setStep(2)}>下一步</button>
          </div>
        </section>
      )}

      {step === 2 && ast && (
        <section className="abf-panel">
          <h2>生成输出</h2>
          {!report ? (
            <>
              <div className="abf-row">
                <div className="abf-field">
                  <label>输出格式</label>
                  <div className="abf-checks">
                    {['epub', 'pdf'].map((f) => (
                      <label key={f}>
                        <input
                          type="checkbox"
                          checked={options.formats.includes(f)}
                          onChange={(e) => {
                            const set = new Set(options.formats);
                            if (e.target.checked) set.add(f);
                            else set.delete(f);
                            setOptions({ formats: Array.from(set) });
                          }}
                        />
                        {f.toUpperCase()}
                      </label>
                    ))}
                  </div>
                </div>
                <div className="abf-field">
                  <label>输出目录</label>
                  <input className="abf-input" value={options.out_dir} onChange={(e) => setOptions({ out_dir: e.target.value })} />
                </div>
              </div>
              <label className="abf-inline">
                <input type="checkbox" checked={options.emit_artwork} onChange={(e) => setOptions({ emit_artwork: e.target.checked })} />
                生成视觉外壳资产（封面 / 卷首 / 章头 / 分隔 / 尾花）
              </label>
              <div className="abf-actions">
                <button className="abf-btn" onClick={() => setStep(1)}>上一步</button>
                <button className="abf-btn primary" onClick={handleGenerate} disabled={busy || !hasOutputFormat}
                  aria-describedby={hasOutputFormat ? undefined : formatReason}>
                  {busy ? '生成中…' : '开始生成'}
                </button>
              </div>
              {!hasOutputFormat && (
                <p className="abf-hint" id={formatReason} role="status">请选择至少一种输出格式（EPUB 或 PDF）。</p>
              )}
            </>
          ) : (
            <ReportView report={report} assets={assets} onAgain={clearBuildReceipt} />
          )}
        </section>
      )}
    </div>
  );
}

export function ReportView({ report, assets, onAgain }: { report: BuildReportDto; assets: AssetsReportDto | null | undefined; onAgain: () => void }) {
  return (
    <div className="abf-report">
      <div className="abf-report-head">
        <span className="abf-badge success">构建完成</span>
        <span>{report.book_title}</span>
        <span className="abf-muted">{report.elapsed_ms} ms · {report.cost_tier}</span>
      </div>
      <dl className="abf-kv">
        <div><dt>章节 / 块</dt><dd>{report.chapters} / {report.blocks}</dd></div>
        <div><dt>缓存命中</dt><dd>{report.cache_hit ? '是' : '否'}</dd></div>
        <div><dt>成本估算</dt><dd>{report.estimated_cost_micros === 0 ? '零成本' : `${report.estimated_cost_micros} µ`}</dd></div>
        <div><dt>EPUB</dt><dd className="mono">{report.epub ?? '—'}</dd></div>
        <div><dt>PDF</dt><dd className="mono">{report.pdf ?? '—'}</dd></div>
        <div><dt>视觉资产</dt><dd>{report.artworks.length} 项</dd></div>
      </dl>
      {assets ? (
        <p className="abf-hint">
          资产路由 {assets.tier}：{assets.notes}；可用 {assets.allowed} 项，隔离 {assets.isolated} 项。
        </p>
      ) : (
        <p className="abf-hint" role="status">
          {assets === undefined ? '资产估算中，不影响导出结果。' : '资产估算暂不可用，不影响导出结果。'}
        </p>
      )}
      {!!assets?.isolated_ids.length && <details aria-label="隔离候选资产">
        <summary>查看隔离候选资产编号（{assets.isolated_ids.length}）</summary>
        <p className="abf-hint">以下是规划器按当前许可设置隔离的目录候选，不是导出文件里的资产清单。</p>
        <ul>{assets.isolated_ids.slice(0, 20).map((id, index) =>
          <li key={index}><code>{id}</code></li>)}</ul>
        {assets.isolated_ids.length > 20 && <p className="abf-hint">仅显示前 20 个编号。</p>}
      </details>}
      <div className="abf-actions">
        <button className="abf-btn" onClick={onAgain}>再生成一本</button>
      </div>
    </div>
  );
}

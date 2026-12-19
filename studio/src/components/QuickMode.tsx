import { useEffect, useState } from 'react';
import { api } from '../ipc';
import { useStudio } from '../state/store';
import { SAMPLE_FILES } from '../samples';
import type { AssetsReportDto, BuildReportDto, VisualPreviewDto } from '../types';

const PRESETS = [
  { id: 'simple', label: '简洁', desc: '无衬线 · 现代阅读' },
  { id: 'literary', label: '文学', desc: '衬线 · 雅致留白' },
  { id: 'business', label: '商务', desc: '紧凑 · 信息密集' },
  { id: 'classic', label: '古典', desc: '竖排 · 传统版式' },
];

const PALETTES = ['墨黑金', '靛蓝', '赭石', '松绿', '玄夜', '青紫'];
const GENRES = ['仙侠', '言情', '悬疑', '诗词', '商务'];
const TIERS = [
  { id: 'L0', label: 'L0 程序化', note: '零成本 / 全程序生成' },
  { id: 'L1', label: 'L1 CC0 典藏', note: '博物馆 CC0 / 零成本' },
  { id: 'L2', label: 'L2 AI 生成', note: '成本最高 / 需端侧模型(M3)' },
];

export function QuickMode() {
  const { ast, options, setOptions, loadAst, setReport, report, busy, setBusy, setError } = useStudio();
  const [step, setStep] = useState(0);
  const [path, setPath] = useState(SAMPLE_FILES[0].path);
  const [assets, setAssets] = useState<AssetsReportDto | null>(null);

  async function handleImport() {
    setBusy(true);
    setError(null);
    try {
      const book = await api.ingestBook(path);
      loadAst(book);
      setStep(1);
    } catch (e) {
      setError(`导入失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleGenerate() {
    if (!ast) return;
    setBusy(true);
    setError(null);
    try {
      const [r, a] = await Promise.all([
        api.buildFromAst(ast, options),
        api.planAssets(options.cost_tier, ast.chapters.length, options.commercial),
      ]);
      setReport(r);
      setAssets(a);
      setStep(2);
    } catch (e) {
      setError(`生成失败：${(e as Error).message}`);
    } finally {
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
            {SAMPLE_FILES.map((f) => (
              <label key={f.path} className={`abf-fileitem ${path === f.path ? 'selected' : ''}`}>
                <input type="radio" name="file" checked={path === f.path} onChange={() => setPath(f.path)} />
                <span className="fi-label">{f.label}</span>
                <span className="fi-path">{f.path}</span>
              </label>
            ))}
          </div>
          <input
            className="abf-input"
            value={path}
            onChange={(e) => setPath(e.target.value)}
            placeholder="或输入绝对路径，如 C:/books/某书.txt"
          />
          <div className="abf-actions">
            <button className="abf-btn primary" onClick={handleImport} disabled={busy || !path.trim()}>
              {busy ? '导入中…' : '导入并解析'}
            </button>
          </div>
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

          <CoverPreview title={ast.title} genre={options.art_direction} palette={options.palette} />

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
                <button className="abf-btn primary" onClick={handleGenerate} disabled={busy}>
                  {busy ? '生成中…' : '开始生成'}
                </button>
              </div>
            </>
          ) : (
            <ReportView report={report} assets={assets} onAgain={() => setReport(null)} />
          )}
        </section>
      )}
    </div>
  );
}

/** 封面实时预览：标题 / 题材 / 配色变化即刷新（确定性美术指导）。 */
function CoverPreview({ title, genre, palette }: { title: string; genre: string | null; palette: number }) {
  const [preview, setPreview] = useState<VisualPreviewDto | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    const t = setTimeout(() => {
      api
        .visualPreview(title, genre, palette)
        .then((p) => {
          if (alive) {
            setPreview(p);
            setFailed(false);
          }
        })
        .catch(() => {
          if (alive) setFailed(true);
        });
    }, 250);
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [title, genre, palette]);

  if (failed) return null;
  return (
    <div className="abf-field">
      <label>封面实时预览</label>
      <div className="abf-cover-preview">
        {preview ? (
          <div className="abf-cover-svg" dangerouslySetInnerHTML={{ __html: preview.cover_svg }} />
        ) : (
          <span className="abf-muted">渲染中…</span>
        )}
        {preview && (
          <div className="abf-cover-meta abf-muted">
            {preview.sheet.name} · 母题 {preview.sheet.motif} · 字体 {preview.sheet.display_family}
          </div>
        )}
      </div>
    </div>
  );
}

export function ReportView({ report, assets, onAgain }: { report: BuildReportDto; assets: AssetsReportDto | null; onAgain: () => void }) {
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
      {assets && (
        <p className="abf-hint">
          资产路由 {assets.tier}：{assets.notes}；可用 {assets.allowed} 项，隔离 {assets.isolated} 项（CC BY-NC 红线）。
        </p>
      )}
      <div className="abf-actions">
        <button className="abf-btn" onClick={onAgain}>再生成一本</button>
      </div>
    </div>
  );
}

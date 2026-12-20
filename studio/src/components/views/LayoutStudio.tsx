// 模块 2：排版工作室。上下文 = IR 结构树 + 设计令牌；画布 = 设备形变书页（真实 AST 内容，按容量分页）。
import { useEffect, useMemo, useRef, useState } from 'react';
import { useStudio, type LayoutTokens, type Vars } from '../../state/store';
import { ArrowDown, ArrowUp, BookStack, FileText, Folder, Merge, Pencil, Scissors } from '../icons';
import { anchorOf, replayClass, shootSightline } from '../fx';
import { stagger } from '../stagger';
import { api } from '../../ipc';
import type { BlockDto, ChapterDto, StructureOp } from '../../types';
import type { I18nKey } from '../../i18n';

const FONT_MAP: Record<LayoutTokens['fontFamily'], string> = {
  serif: 'var(--font-serif)',
  kaiti: 'var(--font-kaiti)',
  sans: 'var(--font-sans)',
  mono: 'var(--font-mono)',
};

const DEVICES: Array<{ key: LayoutTokens['device']; name: I18nKey; sub: I18nKey }> = [
  { key: 'kindle', name: 'lay_dev_kindle', sub: 'lay_dev_kindle_sub' },
  { key: 'ipad', name: 'lay_dev_ipad', sub: 'lay_dev_ipad_sub' },
  { key: 'iphone', name: 'lay_dev_iphone', sub: 'lay_dev_iphone_sub' },
  { key: 'print', name: 'lay_dev_print', sub: 'lay_dev_print_sub' },
  { key: 'html', name: 'lay_dev_html', sub: 'lay_dev_html_sub' },
];

const SIZES: Array<[number, I18nKey]> = [[13.5, 'lay_opt_compact'], [15, 'lay_opt_classic'], [17, 'lay_opt_large']];
const FONTS: Array<[LayoutTokens['fontFamily'], string]> = [
  ['serif', 'Songti Serif 宋体'], ['kaiti', 'Kaiti 楷体'], ['sans', 'Heiti Sans 黑体'], ['mono', 'Geist Mono'],
];
const INDENTS: Array<[number, I18nKey]> = [[2, 'lay_opt_indent_std'], [0, 'lay_opt_indent_modern']];
const MAX_TREE_CHAPTERS = 12;
// 书页可用高度（510px 版心 − 上下内边距 − 书眉）与各设备的版心宽度。
const PAGE_INNER_HEIGHT = 402;
const PAGE_INNER_WIDTH: Record<LayoutTokens['device'], number> = { kindle: 370, ipad: 358, iphone: 248, print: 358, html: 358 };

/** 单页容量估算：按版心宽度、字号与行高推算可容纳的 CJK 字符数（留 14% 给两端对齐损耗）。 */
function pageCapacity(device: LayoutTokens['device'], fontSize: number, lineHeight: number): number {
  const perLine = Math.max(6, Math.floor(PAGE_INNER_WIDTH[device] / fontSize));
  const lines = Math.max(4, Math.floor(PAGE_INNER_HEIGHT / (fontSize * lineHeight)));
  return Math.floor(perLine * lines * 0.86);
}

const SEPARATOR_RE = /^[＊*※·・•━—－=＝~～]{1,4}(?:[\s　]*[＊*※·・•━—－=＝~～]{1,4})*$/;
const NOTE_RE = /^注[：:]/;

/** 展示语义：真实摄取区分标题 / 段落 / 诗行组 / 语义块；分隔符与「注：」在排版时识别。 */
type DisplayKind =
  | 'separator'
  | 'note'
  | 'verse'
  | 'dialogue'
  | 'stage_direction'
  | 'exercise'
  | 'knowledge'
  | 'sidebar'
  | 'paragraph';

function displayKind(b: BlockDto): DisplayKind {
  if (b.kind === 'separator') return 'separator';
  if (b.kind === 'verse') return 'verse';
  if (
    b.kind === 'dialogue' ||
    b.kind === 'stage_direction' ||
    b.kind === 'exercise' ||
    b.kind === 'knowledge' ||
    b.kind === 'sidebar'
  ) {
    return b.kind;
  }
  const text = b.text.trim();
  if (SEPARATOR_RE.test(text)) return 'separator';
  if (b.kind === 'quote' || NOTE_RE.test(text)) return 'note';
  return 'paragraph';
}

/** 按容量把章内块切成书页；单个超长块独占一页，不做拆分。 */
function paginate(blocks: BlockDto[], capacity: number): BlockDto[][] {
  const pages: BlockDto[][] = [];
  let current: BlockDto[] = [];
  let used = 0;
  for (const b of blocks) {
    if (b.kind === 'heading') continue;
    // 花饰、脚注药丸与语义框的留白折算为等效字符数；诗行按行数放宽。
    const kind = displayKind(b);
    const extra =
      kind === 'separator' ? 40
        : kind === 'note' ? 24
          : kind === 'verse' ? b.text.split('\n').length * 8
            : kind === 'exercise' || kind === 'knowledge' ? 30
              : kind === 'sidebar' ? 16
                : kind === 'stage_direction' ? 12
                  : 10;
    const cost = Array.from(b.text).length + extra;
    if (current.length > 0 && used + cost > capacity) {
      pages.push(current);
      current = [];
      used = 0;
    }
    current.push(b);
    used += cost;
  }
  if (current.length > 0) pages.push(current);
  return pages;
}

/** 章首首段下沉首字，其余段落首行缩进；诗行组按行居中排布；语义块按专用版式渲染。 */
function renderBlocks(blocks: BlockDto[], dropCap: boolean, indent: number) {
  let capUsed = false;
  return blocks.map((b, i) => {
    const kind = displayKind(b);
    if (kind === 'separator') return <div className="fleuron" key={i}>— ❖ —</div>;
    if (kind === 'verse') {
      return (
        <p className="book-verse" key={i}>
          {b.text.split('\n').map((line, li) => (
            <span key={li} className="book-verse-line">{line}</span>
          ))}
        </p>
      );
    }
    if (kind === 'dialogue') return <p className="book-dialogue" key={i}>{b.text}</p>;
    if (kind === 'stage_direction') return <p className="book-stage-direction" key={i}>{b.text}</p>;
    if (kind === 'exercise') return <div className="book-box book-exercise" key={i}>{b.text}</div>;
    if (kind === 'knowledge') return <div className="book-box book-knowledge" key={i}>{b.text}</div>;
    if (kind === 'sidebar') return <aside className="book-sidebar" key={i}>{b.text}</aside>;
    if (kind === 'note') return <div key={i}><span className="footnote-pill">{b.text}</span></div>;
    if (dropCap && !capUsed) {
      capUsed = true;
      const [first, ...rest] = Array.from(b.text);
      return (
        <p className="book-p" style={{ textIndent: 0 }} key={i}>
          <span className="drop-cap">{first}</span>{rest.join('')}
        </p>
      );
    }
    return <p className="book-p" style={{ textIndent: `${indent}em` }} key={i}>{b.text}</p>;
  });
}

/** 拆分位置：优先在第二个标题块前拆，否则取块数中点。 */
function splitPoint(ch: ChapterDto): number {
  const idx = ch.blocks.findIndex((b, i) => i > 0 && b.kind === 'heading');
  if (idx > 0) return idx;
  return Math.max(1, Math.floor(ch.blocks.length / 2));
}

export function LayoutContext() {
  const { t, ast, setAst, layout, setLayout, toast, options, setOptions } = useStudio();
  const chapters = ast?.chapters ?? [];
  const chIdx = Math.min(layout.chapterIdx, Math.max(0, chapters.length - 1));
  const [renaming, setRenaming] = useState<{ index: number; value: string } | null>(null);
  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const [overIdx, setOverIdx] = useState<number | null>(null);
  const [structBusy, setStructBusy] = useState(false);

  async function applyStructure(op: StructureOp, okKey: I18nKey, vars?: Vars) {
    if (!ast || structBusy) return;
    setStructBusy(true);
    try {
      const next = await api.structureEdit(ast, op);
      setAst(next);
      setLayout({ chapterIdx: Math.min(layout.chapterIdx, Math.max(0, next.chapters.length - 1)) });
      toast(t(okKey, vars), '#12B76A');
    } catch (e) {
      toast(t('toast_struct_fail', { msg: (e as Error).message }), '#F04438');
    } finally {
      setStructBusy(false);
    }
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('lay_title')}</h1>
        <div className="panel-subtitle">{t('lay_sub')}</div>
      </div>

      <div className="stagger-item" style={stagger(1, { marginTop: 16 })}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
          <span style={{ fontSize: 12, fontWeight: 700 }}>{t('lay_doc_struct')}</span>
          <span className="mono" style={{ fontSize: 11, color: 'var(--vermilion)' }}>IR v3.3</span>
        </div>
        <div className="ir-tree">
          <div className="ir-group"><FileText size={13} /> {t('lay_front')}</div>
          <div className="ir-node"><span>{t('lay_cover_node')}</span></div>
          <div className="ir-node"><span>{t('lay_colophon_node')}{options.colophon ? '' : t('lay_colophon_off')}</span></div>
          <div className="ir-group"><Folder size={13} /> {t('lay_body')}</div>
          {chapters.length === 0 && <div className="ir-node"><span>{t('lay_chapters_empty')}</span></div>}
          {chapters.slice(0, MAX_TREE_CHAPTERS).map((c, i) => {
            const isRenaming = renaming?.index === i;
            return (
              <div
                key={c.id}
                className={`ir-node ir-chapter ${chIdx === i ? 'active' : ''} ${overIdx === i && dragIdx !== null && dragIdx !== i ? 'drop-target' : ''}`}
                draggable={!isRenaming}
                onDragStart={(e) => {
                  setDragIdx(i);
                  e.dataTransfer.effectAllowed = 'move';
                  e.dataTransfer.setData('text/plain', String(i));
                }}
                onDragOver={(e) => {
                  if (dragIdx !== null && dragIdx !== i) {
                    e.preventDefault();
                    setOverIdx(i);
                  }
                }}
                onDragLeave={() => { if (overIdx === i) setOverIdx(null); }}
                onDrop={(e) => {
                  e.preventDefault();
                  if (dragIdx !== null && dragIdx !== i) {
                    void applyStructure({ kind: 'move', from: dragIdx, to: i }, 'toast_struct_moved');
                  }
                  setDragIdx(null);
                  setOverIdx(null);
                }}
                onDragEnd={() => { setDragIdx(null); setOverIdx(null); }}
                onClick={(e) => {
                  if (isRenaming) return;
                  setLayout({ chapterIdx: i });
                  shootSightline(anchorOf(e.currentTarget), document.getElementById('book-spread'));
                }}
              >
                {isRenaming ? (
                  <input
                    className="ir-rename"
                    autoFocus
                    value={renaming.value}
                    aria-label={t('lay_struct_rename')}
                    onClick={(e) => e.stopPropagation()}
                    onChange={(e) => setRenaming({ index: i, value: e.target.value })}
                    onBlur={() => {
                      const v = renaming.value.trim();
                      if (v && v !== c.title) void applyStructure({ kind: 'rename', index: i, title: v }, 'toast_struct_renamed');
                      setRenaming(null);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') { e.preventDefault(); e.currentTarget.blur(); }
                      if (e.key === 'Escape') { e.preventDefault(); setRenaming(null); }
                    }}
                  />
                ) : (
                  <span className="ellipsis" title={c.title} style={{ flex: 1, minWidth: 0 }}>{c.title}</span>
                )}
                {!isRenaming && (
                  <span className="ir-actions" onClick={(e) => e.stopPropagation()}>
                    <button className="ir-act" disabled={i === 0 || structBusy} aria-label={t('lay_struct_up')} title={t('lay_struct_up')} onClick={() => void applyStructure({ kind: 'move', from: i, to: i - 1 }, 'toast_struct_moved')}><ArrowUp size={12} /></button>
                    <button className="ir-act" disabled={i === chapters.length - 1 || structBusy} aria-label={t('lay_struct_down')} title={t('lay_struct_down')} onClick={() => void applyStructure({ kind: 'move', from: i, to: i + 1 }, 'toast_struct_moved')}><ArrowDown size={12} /></button>
                    <button className="ir-act" disabled={structBusy} aria-label={t('lay_struct_rename')} title={t('lay_struct_rename')} onClick={() => setRenaming({ index: i, value: c.title })}><Pencil size={12} /></button>
                    <button className="ir-act" disabled={i === chapters.length - 1 || structBusy} aria-label={t('lay_struct_merge')} title={t('lay_struct_merge')} onClick={() => void applyStructure({ kind: 'merge', index: i }, 'toast_struct_merged')}><Merge size={12} /></button>
                    <button className="ir-act" disabled={c.blocks.length < 2 || structBusy} aria-label={t('lay_struct_split')} title={t('lay_struct_split')} onClick={() => void applyStructure({ kind: 'split', index: i, at_block: splitPoint(c) }, 'toast_struct_split')}><Scissors size={12} /></button>
                  </span>
                )}
                {chIdx === i && !isRenaming && <span className="ir-dot" />}
              </div>
            );
          })}
          {chapters.length > MAX_TREE_CHAPTERS && (
            <div className="ir-node"><span>{t('lay_more_chapters', { n: chapters.length - MAX_TREE_CHAPTERS })}</span></div>
          )}
          <div className="ir-group"><BookStack size={13} /> {t('lay_back')}</div>
          <div className="ir-node"><span>{t('lay_glossary_node')}</span></div>
        </div>
      </div>

      <div className="stagger-item" style={stagger(2, { marginTop: 18, paddingTop: 14, borderTop: '1px solid var(--border)' })}>
        <div style={{ fontSize: 12, fontWeight: 700, marginBottom: 8 }}>{t('lay_tokens')}</div>
        <div className="token-row">
          <span>{t('lay_tok_scale')}</span>
          <select className="token-select" aria-label={t('lay_tok_scale')} value={layout.fontSize}
            onChange={(e) => setLayout({ fontSize: Number(e.target.value) })}>
            {SIZES.map(([v, k]) => <option key={v} value={v}>{t(k)}</option>)}
          </select>
        </div>
        <div className="token-row">
          <span>{t('lay_tok_font')}</span>
          <select className="token-select" aria-label={t('lay_tok_font')} value={layout.fontFamily}
            onChange={(e) => setLayout({ fontFamily: e.target.value as LayoutTokens['fontFamily'] })}>
            {FONTS.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
          </select>
        </div>
        <div className="token-row">
          <span>{t('lay_tok_lineheight')}</span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <input type="range" min={1.35} max={2.15} step={0.05} value={layout.lineHeight} aria-label={t('lay_tok_lineheight')}
              onChange={(e) => setLayout({ lineHeight: Number(e.target.value) })} style={{ width: 82 }} />
            <span className="mono" style={{ fontSize: 11, width: 30 }}>{layout.lineHeight.toFixed(2)}</span>
          </div>
        </div>
        <div className="token-row">
          <span>{t('lay_tok_indent')}</span>
          <select className="token-select" aria-label={t('lay_tok_indent')} value={layout.indent}
            onChange={(e) => setLayout({ indent: Number(e.target.value) })}>
            {INDENTS.map(([v, k]) => <option key={v} value={v}>{t(k)}</option>)}
          </select>
        </div>
        <div className="token-row" style={{ border: 'none' }}>
          <span>{t('lay_tok_vrl')}</span>
          <button
            className={`toggle-switch ${layout.verticalRL ? 'on' : ''}`}
            role="switch"
            aria-checked={layout.verticalRL}
            aria-label={t('lay_tok_vrl')}
            onClick={() => {
              setLayout({ verticalRL: !layout.verticalRL });
              setOptions({ vertical: !layout.verticalRL });
              toast(t(layout.verticalRL ? 'toast_vrl_off' : 'toast_vrl_on'), '#F04438');
            }}
          />
        </div>
      </div>
    </>
  );
}

export function LayoutCanvas() {
  const { t, ast, layout, setLayout, toast, options } = useStudio();
  const chapters = ast?.chapters ?? [];
  const chIdx = Math.min(layout.chapterIdx, Math.max(0, chapters.length - 1));
  const chapter = chapters[chIdx];
  const title = chapter?.title ?? t('lay_sample_chapter');
  const header = `${ast?.title ?? 'autobookforge'} · ${title}`;
  const [spread, setSpread] = useState(0);
  const spreadRef = useRef<HTMLDivElement>(null);
  const { device, verticalRL } = layout;

  // 同源预览：由导出器把当前 AST 编译为 Reflowable HTML（与 EPUB 正文同源），仅在该页签下编译。
  const [previewHtml, setPreviewHtml] = useState<string | null>(null);
  useEffect(() => {
    if (device !== 'html' || !ast) return;
    let alive = true;
    api
      .renderPreviewHtml(ast, options)
      .then((html) => { if (alive) setPreviewHtml(html); })
      .catch(() => { if (alive) setPreviewHtml(null); });
    return () => { alive = false; };
  }, [device, ast, options]);

  // 章节切换 / 直排切换 → 3D 翻页；切到 Kindle → 墨水屏整屏刷新。首次挂载不重放。
  const prev = useRef({ chIdx, device, vrl: verticalRL });
  useEffect(() => {
    const p = prev.current;
    prev.current = { chIdx, device, vrl: verticalRL };
    const el = spreadRef.current;
    if (!el || (p.chIdx === chIdx && p.device === device && p.vrl === verticalRL)) return;
    replayClass(el, device !== p.device && device === 'kindle' ? 'eink-flash' : 'page-flip');
  }, [chIdx, device, verticalRL]);

  const pages = useMemo(
    () => paginate(chapter?.blocks ?? SAMPLE_BLOCKS, pageCapacity(layout.device, layout.fontSize, layout.lineHeight)),
    [chapter, layout.device, layout.fontSize, layout.lineHeight],
  );
  const perSpread = layout.device === 'kindle' || layout.device === 'iphone' ? 1 : 2;
  const spreads = Math.max(1, Math.ceil(pages.length / perSpread));
  useEffect(() => {
    setSpread(0);
  }, [chIdx, layout.device, layout.fontSize, layout.lineHeight]);

  const s = Math.min(spread, spreads - 1);
  const left = pages[s * perSpread] ?? [];
  const right = perSpread === 2 ? pages[s * perSpread + 1] ?? [] : [];
  const pageNo = (offset: number) => s * perSpread + offset + 1;

  function pageBody(blocks: BlockDto[], dropCap: boolean, no: number, chapterEnd: boolean) {
    return (
      <>
        <div className="running-header">{header}</div>
        {blocks.length > 0 ? renderBlocks(blocks, dropCap, layout.indent) : (
          <div style={{ textAlign: 'center', marginTop: 120, fontFamily: 'var(--font-serif)', fontSize: 13, color: 'var(--slate-light)', letterSpacing: '0.2em' }}>
            {chapterEnd ? t('lay_chapter_end') : ''}
          </div>
        )}
        <div className="running-footer">{no}</div>
      </>
    );
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12, flexWrap: 'wrap' })}>
        <div style={{ fontSize: 19, fontWeight: 700, fontFamily: 'var(--font-serif)' }}>{title}</div>
        <div className="device-tabs">
          {DEVICES.map((d) => (
            <button
              key={d.key}
              className={`device-btn ${layout.device === d.key ? 'active' : ''}`}
              onClick={() => {
                setLayout({ device: d.key });
                toast(t(d.key === 'kindle' ? 'toast_kindle' : 'toast_device', { name: t(d.name) }), '#111113');
              }}
            >
              <div style={{ fontSize: 11.5, fontWeight: 700 }}>{t(d.name)}</div>
              <span className="d-sub">{t(d.sub)}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="book-stage stagger-item" style={stagger(1)}>
        {layout.device === 'html' ? (
          <div className="book-spread mode-html" id="book-spread" ref={spreadRef} style={{ display: 'block' }}>
            {previewHtml ? (
              <iframe title={t('lay_dev_html')} sandbox="" srcDoc={previewHtml} style={{ display: 'block', width: '100%', height: 510, border: 0, borderRadius: 12 }} />
            ) : (
              <div className="mono" style={{ display: 'grid', placeItems: 'center', minHeight: 510, fontSize: 12, color: 'var(--slate-light)' }}>
                {ast ? t('lay_html_loading') : t('ov_import_hint')}
              </div>
            )}
          </div>
        ) : (
          <div
            className={`book-spread mode-${layout.device} ${layout.verticalRL ? 'vertical-rl' : ''}`}
            id="book-spread"
            ref={spreadRef}
            style={{ fontFamily: FONT_MAP[layout.fontFamily], fontSize: layout.fontSize, lineHeight: layout.lineHeight }}
          >
            <div className="book-page page-left">{pageBody(left, s === 0, pageNo(0), false)}</div>
            {perSpread === 2 && <div className="book-page page-right">{pageBody(right, false, pageNo(1), true)}</div>}
          </div>
        )}
      </div>

      {layout.device !== 'html' && (
        <div className="stagger-item" style={stagger(2, { display: 'flex', justifyContent: 'center', alignItems: 'center', gap: 10, marginTop: 10 })}>
          <button className="btn-secondary" style={{ padding: '3px 11px', fontSize: 13 }} aria-label={t('lay_prev_page')} disabled={s === 0} onClick={() => setSpread(s - 1)}>‹</button>
          <span className="mono" style={{ fontSize: 11, color: 'var(--slate-light)' }}>{t('lay_spread', { n: s + 1, total: spreads })}</span>
          <button className="btn-secondary" style={{ padding: '3px 11px', fontSize: 13 }} aria-label={t('lay_next_page')} disabled={s >= spreads - 1} onClick={() => setSpread(s + 1)}>›</button>
        </div>
      )}

      <div className="mono stagger-item" style={stagger(3, { fontSize: 11, color: 'var(--slate-light)', textAlign: 'center', marginTop: 4 })}>
        {t('lay_tokens_caption')}: {layout.fontSize}px / {layout.lineHeight} / indent {layout.indent}em / {t(layout.verticalRL ? 'lay_dir_vertical' : 'lay_dir_horizontal')} • Live Book IR
      </div>
    </>
  );
}

const SAMPLE_TEXT_P1 = '这是示例段落。点击 Overview 的拖拽区导入真实书稿后，此处将由 Book IR 驱动实时排版。';
const SAMPLE_BLOCKS: BlockDto[] = [
  { kind: 'paragraph', text: SAMPLE_TEXT_P1 },
  { kind: 'paragraph', text: '排版工作室支持四种设备形变：Kindle 墨水屏、iPad 双页摊开、iPhone 重排与 Typst 印刷 PDF。' },
  { kind: 'separator', text: '＊' },
  { kind: 'quote', text: '[1] 引文块会渲染为朱红脚注药丸，与出版物的注释体系一致。' },
  { kind: 'paragraph', text: '设计令牌（字号 / 字族 / 行高 / 缩进 / 直排）即时生效，并同步写回 Bookfile 构建选项。' },
];

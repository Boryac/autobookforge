import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { BlockDto, BookAst, ChapterDto } from '../types';
import './linkedChapterPreview.css';

export function PreviewChapterBlocks({ blocks, activeIndex }: { blocks: BlockDto[]; activeIndex?: number }) {
  return blocks.map((b, index) => {
    if (b.kind === 'separator') return <hr key={index} className="abf-sep" />;
    const anchor = { 'data-draft-block-index': index, 'data-linked-anchor': index === activeIndex ? 'active' : undefined };
    if (b.kind === 'heading') {
      const Tag = (`h${Math.min(6, Math.max(3, (b.level ?? 1) + 2))}`) as 'h3';
      return <Tag key={index} {...anchor} className="abf-h">{b.text}</Tag>;
    }
    if (b.kind === 'quote') return <blockquote key={index} {...anchor} className="abf-quote">{b.text}</blockquote>;
    return <p key={index} {...anchor} className="abf-p">{b.text}</p>;
  });
}

const kinds = { paragraph: '段落', heading: '标题', quote: '引用' } as const;
const widths = [{ width: 320, name: '窄版' }, { width: 680, name: '宽版' }] as const;
type Anchor = { source: BookAst; chapter: ChapterDto; index: number; block: BlockDto };

export function LinkedChapterPreview({ source, chapter }: { source: BookAst; chapter: ChapterDto }) {
  const [anchor, setAnchor] = useState<Anchor | null>(null);
  const narrow = useRef<HTMLDivElement>(null);
  const wide = useRef<HTMLDivElement>(null);
  const active = anchor?.source === source && anchor.chapter === chapter &&
    chapter.blocks[anchor.index] === anchor.block ? anchor : null;
  // A restore may reuse the same AST or chapter object; don't resurrect an older choice.
  useLayoutEffect(() => { setAnchor(null); }, [source, chapter]);
  useLayoutEffect(() => {
    for (const view of [narrow.current, wide.current]) {
      if (!view) continue;
      const block = active && view.querySelector<HTMLElement>(`[data-draft-block-index="${active.index}"]`);
      view.scrollTop = block ? view.scrollTop + block.getBoundingClientRect().top - view.getBoundingClientRect().top - 12 : 0;
    }
  }, [active, source, chapter]);
  const allowed = useMemo(() => chapter.blocks.length <= 500 &&
    chapter.blocks.reduce((total, block) => total + block.text.length, 0) <= 120_000, [chapter]);
  if (!allowed) return <p className="abf-hint">此章节超出双栏对照限额。仍可使用下方的单栏预览。</p>;
  return <section aria-label="同章宽窄对照">
    <p className="abf-hint">同一正文在两种浏览器宽度下的对照，可同步定位同一处内容。不代表设备实测、纸书或 EPUB 成品。</p>
    <label>同步定位正文 <select value={active?.index.toString() ?? ''} onChange={event => {
      const value = event.currentTarget.value;
      const index = Number(value), block = chapter.blocks[index];
      setAnchor(value && Number.isInteger(index) && block && block.kind !== 'separator' ?
        { source, chapter, index, block } : null);
    }}>
      <option value="">章节开头</option>
      {chapter.blocks.map((block, index) => block.kind !== 'separator' &&
        <option key={index} value={index}>第 {index + 1} 块 · {kinds[block.kind]} · {Array.from(block.text.slice(0, 56)).slice(0, 24).join('') || '空'}</option>)}
    </select></label>
    <div className="abf-linked-grid">
      {widths.map(({ width, name }, index) => <section key={width} aria-label={name + '正文'}>
        <h3>{name} · {width} px</h3>
        <div ref={index ? wide : narrow} className="abf-linked-viewport" tabIndex={0} aria-label={name + '滚动区域'} role="region">
          <div className="abf-frame abf-linked-content" style={{ width }}>
            <h4 className="abf-chapter-title">{chapter.title}</h4>
            <PreviewChapterBlocks blocks={chapter.blocks} activeIndex={active?.index} />
          </div>
        </div>
      </section>)}
    </div>
  </section>;
}

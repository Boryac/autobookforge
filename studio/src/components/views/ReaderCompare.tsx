import { useLayoutEffect, useRef } from 'react';
import { anchorAt, offsetAt, type BlockRange } from '../../core/readerAnchor';
import { useStudio } from '../../state/store';
import type { BlockDto } from '../../types';

const profiles = [
  { zh: '墨水屏', en: 'E-ink', bg: '#ece7dc', ink: '#252522', width: 280, font: 14, line: 1.6 },
  { zh: '平板', en: 'Tablet', bg: '#ffffff', ink: '#1e293b', width: 410, font: 17, line: 1.55 },
  { zh: '手机 · 夜间大字', en: 'Phone · dark / large text', bg: '#171a21', ink: '#f6f7fb', width: 240, font: 22, line: 1.75 },
] as const;

function ranges(viewport: HTMLElement): BlockRange[] {
  const origin = viewport.getBoundingClientRect().top + viewport.clientTop - viewport.scrollTop;
  return Array.from(viewport.querySelectorAll<HTMLElement>('[data-reader-block]'), node => {
    const box = node.getBoundingClientRect();
    return { start: box.top - origin, end: box.bottom - origin };
  });
}

function displayBlock(block: BlockDto) {
  if (block.kind === 'separator') return <div aria-hidden style={{ textAlign: 'center' }}>＊</div>;
  if (block.kind === 'heading') return <h3 style={{ fontSize: '1.15em', margin: 0 }}>{block.text}</h3>;
  if (block.kind === 'quote') return <blockquote style={{ margin: 0, paddingLeft: '.75em', borderLeft: '2px solid currentColor' }}>{block.text}</blockquote>;
  return <p style={{ margin: 0 }}>{block.text}</p>;
}

export function ReaderCompare({ blocks }: { blocks: BlockDto[] }) {
  const { lang } = useStudio();
  const refs = useRef<Array<HTMLDivElement | null>>([]);
  const expected = useRef<Array<number | undefined>>([]);
  const frame = useRef(0);
  const generation = useRef(0);
  const snapshot = useRef(blocks);
  useLayoutEffect(() => () => {
    generation.current++;
    window.cancelAnimationFrame(frame.current);
  }, []);
  useLayoutEffect(() => {
    const previous = snapshot.current;
    snapshot.current = blocks;
    if (previous === blocks || (previous.length === blocks.length && previous.every((block, index) => {
      const next = blocks[index];
      return block.kind === next.kind && block.text === next.text && block.level === next.level && block.translation === next.translation;
    }))) return;
    generation.current++;
    window.cancelAnimationFrame(frame.current);
    expected.current = [];
    refs.current.forEach((viewport, index) => {
      if (viewport && viewport.scrollTop !== 0) {
        expected.current[index] = 0;
        viewport.scrollTop = 0;
      }
    });
  }, [blocks]);

  function onScroll(index: number, viewport: HTMLDivElement) {
    const programmatic = expected.current[index];
    expected.current[index] = undefined;
    if (programmatic !== undefined && Math.abs(viewport.scrollTop - programmatic) < 2) return;
    window.cancelAnimationFrame(frame.current);
    const scheduledFor = generation.current;
    frame.current = window.requestAnimationFrame(() => {
      if (generation.current !== scheduledFor || refs.current[index] !== viewport) return;
      const anchor = anchorAt(ranges(viewport), viewport.scrollTop);
      if (!anchor) return;
      refs.current.forEach((target, targetIndex) => {
        if (!target || targetIndex === index) return;
        const top = offsetAt(ranges(target), anchor);
        if (top === undefined) return;
        const actual = Math.max(0, Math.min(top, target.scrollHeight - target.clientHeight));
        if (Math.abs(target.scrollTop - actual) < 1) return;
        expected.current[targetIndex] = actual;
        target.scrollTop = actual;
      });
    });
  }

  return (
    <section style={{ padding: 12, width: '100%', boxSizing: 'border-box' }} aria-label={lang === 'en' ? 'Synchronized reader preview' : '多端同步预览'}>
      <p>{lang === 'en' ? 'Scroll any reader. The others follow the same paragraph. Device layouts are simulations.' : '滚动任意视图，其他设备会跟到同一段落。设备样式为仿真。'}</p>
      {blocks.length > 0 ? <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap' }}>
        {profiles.map((profile, i) => {
          const title = profile[lang];
          return <section key={profile.en} style={{ flex: '1 1 175px', maxWidth: profile.width, minWidth: 0 }} aria-label={title}>
            <h3 style={{ fontSize: 13, margin: '0 0 6px' }}>{title}</h3>
            <div role="region" aria-label={title} tabIndex={0} ref={node => { refs.current[i] = node; }} onScroll={e => onScroll(i, e.currentTarget)}
              style={{ height: 440, overflow: 'auto', overscrollBehavior: 'contain', background: profile.bg, color: profile.ink, padding: 10, boxSizing: 'border-box', borderRadius: 8, fontSize: profile.font, lineHeight: profile.line, overflowWrap: 'anywhere' }}>
              {blocks.map((block, j) => <div key={j} data-reader-block style={{ whiteSpace: 'pre-wrap', paddingBottom: '.65em' }}>{displayBlock(block)}</div>)}
            </div>
          </section>;
        })}
      </div> : <p>{lang === 'en' ? 'No chapter content yet.' : '当前章节没有内容。'}</p>}
    </section>
  );
}

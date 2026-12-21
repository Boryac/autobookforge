// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { DiffViewer } from '../components/DiffViewer';
import { reviewEncoding } from './encodingReview';
import { StudioProvider } from '../state/store';
import type { ChapterDto } from '../types';

function chapterOf(blocks: string[]): ChapterDto {
  return {
    id: 'synthetic-encoding',
    title: 'Synthetic',
    word_count: 0,
    blocks: blocks.map((text) => ({ kind: 'paragraph', text })),
  };
}

it('finds only exact U+FFFD, counts codepoint columns after synthetic emoji, and ignores question marks', () => {
  const chapter: ChapterDto = { id: 'synthetic-encoding', title: 'Synthetic', word_count: 0, blocks: [
    { kind: 'paragraph', text: 'Is this okay? 真的吗？???' },
    { kind: 'separator', text: '' },
    { kind: 'heading', text: '\u{1F600}\uFFFD\u5c3e' },
    { kind: 'quote', text: 'a\uFFFD\u{1F680}\uFFFD' },
  ] };
  const snapshot = JSON.stringify(chapter);
  expect(reviewEncoding(chapter)).toEqual({
    state: 'ready',
    findings: [
      { block: 3, column: 2, glyph: '\uFFFD', context: '\u{1F600}\uFFFD\u5c3e' },
      { block: 4, column: 2, glyph: '\uFFFD', context: 'a\uFFFD\u{1F680}\uFFFD' },
      { block: 4, column: 4, glyph: '\uFFFD', context: 'a\uFFFD\u{1F680}\uFFFD' },
    ],
  });
  expect(JSON.stringify(chapter)).toBe(snapshot);
  expect(reviewEncoding(chapterOf([]))).toEqual({ state: 'ready', findings: [] });
  expect(reviewEncoding(chapterOf(['plain ? and ？ only \uFFFC']))).toEqual({ state: 'ready', findings: [] });
});

it('enforces 100 findings, 1000 blocks, and 128k UTF-16 units without partial results', () => {
  expect(reviewEncoding(chapterOf(Array.from({ length: 1000 }, () => '')))).toEqual({ state: 'ready', findings: [] });
  expect(reviewEncoding(chapterOf(Array.from({ length: 1001 }, () => '')))).toEqual({ state: 'limited' });

  expect(reviewEncoding(chapterOf(['\u{1F600}'.repeat(64_000)]))).toEqual({ state: 'ready', findings: [] });
  expect(reviewEncoding(chapterOf(['\u{1F600}'.repeat(64_000) + 'x']))).toEqual({ state: 'limited' });

  const exact = reviewEncoding(chapterOf(['\uFFFD'.repeat(100)]));
  expect(exact.state).toBe('ready');
  if (exact.state === 'ready') {
    expect(exact.findings).toHaveLength(100);
    expect(exact.findings[99]).toMatchObject({ block: 1, column: 100, glyph: '\uFFFD' });
  }
  expect(reviewEncoding(chapterOf(['x' + '\uFFFD'.repeat(100), '\uFFFD']))).toEqual({ state: 'limited' });
});

it('renders bilingual findings with block and codepoint column, hides stale results, and never edits', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const chapter: ChapterDto = { id: 'synthetic-view', title: 'Synthetic', word_count: 0, blocks: [
    { kind: 'paragraph', text: '普通问号? 全角问号？' },
    { kind: 'heading', text: '\u{1F319}\u574f\uFFFD\u5b57' },
    { kind: 'quote', text: '\u7b2c\u4e8c\u5904\uFFFD' },
  ] };
  const snapshot = JSON.stringify(chapter);
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const panel = () => host.querySelector('[aria-label="编码字符检查"]');
  const requestButton = () => [...host.querySelectorAll('button')].find(
    (node) => node.textContent?.trim() === '检查编码字符',
  )!;
  const show = (draft?: ChapterDto) => act(() => root.render(h(StudioProvider, {
    children: h(DiffViewer, { chapter: draft, originalChapter: chapter }),
  })));
  try {
    await show(chapter);
    expect(panel()).toBeNull();
    const request = requestButton();
    expect(request).toBeDefined();
    await act(() => request.click());
    const section = panel()!;
    expect(section.textContent).toContain('\u79bb\u7ebf\u68c0\u67e5');
    expect(section.textContent).toContain('Offline');
    expect(section.textContent).toContain('U+FFFD');
    const rows = [...section.querySelectorAll('li')].map((node) => node.textContent);
    expect(rows).toHaveLength(2);
    expect(rows[0]).toContain('\u7b2c 2 \u5757');
    expect(rows[0]).toContain('\u7801\u70b9\u5217 3');
    expect(rows[0]).toContain('block 2');
    expect(rows[0]).toContain('codepoint column 3');
    expect(rows[0]).toContain('\u574f\uFFFD\u5b57');
    expect(rows[1]).toContain('\u7b2c 3 \u5757');
    expect(rows[1]).toContain('\u7801\u70b9\u5217 4');
    expect(rows[1]).toContain('\u7b2c\u4e8c\u5904\uFFFD');
    expect(rows.some((row) => row?.includes('\u2192'))).toBe(false);
    expect(JSON.stringify(chapter)).toBe(snapshot);
    expect(host.querySelector('ins, del')).toBeNull();

    await show({ ...chapter });
    expect(panel()).toBeNull();

    const freshRequest = requestButton();
    await act(() => freshRequest.click());
    expect([...panel()!.querySelectorAll('li')]).toHaveLength(2);

    await show(undefined);
    expect(panel()).toBeNull();
    expect(JSON.stringify(chapter)).toBe(snapshot);
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('shows no partial findings in the view above the limit', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const chapter: ChapterDto = { id: 'synthetic-limit', title: 'Limit', word_count: 0, blocks: [
    { kind: 'paragraph', text: '\uFFFD'.repeat(101) },
  ] };
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const show = () => act(() => root.render(h(StudioProvider, {
    children: h(DiffViewer, { chapter, originalChapter: chapter }),
  })));
  try {
    await show();
    const request = [...host.querySelectorAll('button')].find(
      (node) => node.textContent?.trim() === '检查编码字符',
    )!;
    await act(() => request.click());
    const section = host.querySelector('[aria-label="编码字符检查"]')!;
    expect(section.textContent).toContain('\u8d85\u51fa\u68c0\u67e5\u8303\u56f4');
    expect(section.textContent).toContain('No partial results');
    expect(section.querySelectorAll('li')).toHaveLength(0);
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('flags exact XML 1.0 forbidden codepoints without flagging XML whitespace or supplementary text', () => {
  const draft = chapterOf(['𠀀甲\u000B乙\uFFFE\t\n\r?']);
  const snapshot = JSON.stringify(draft);
  expect(reviewEncoding(draft)).toEqual({
    state: 'ready',
    findings: [
      { block: 1, column: 3, glyph: '[U+000B]', xmlCodePoint: 'U+000B', context: '𠀀甲[U+000B]乙[U+FFFE]\t\n\r?' },
      { block: 1, column: 5, glyph: '[U+FFFE]', xmlCodePoint: 'U+FFFE', context: '𠀀甲[U+000B]乙[U+FFFE]\t\n\r?' },
    ],
  });
  expect(JSON.stringify(draft)).toBe(snapshot);
  expect(reviewEncoding(chapterOf(['\uFFFD'.repeat(100) + '\u000B']))).toEqual({ state: 'limited' });
});

it('renders controls as visible codepoint labels and marks this as advisory only', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const chapter = chapterOf(['𠀀甲\u000B乙\uFFFE']);
  const snapshot = JSON.stringify(chapter);
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(h(DiffViewer, { chapter, originalChapter: chapter })));
    const button = [...host.querySelectorAll('button')].find(node => node.textContent === '检查编码字符');
    expect(button).toBeTruthy();
    await act(() => { button!.click(); });
    const view = host.querySelector('[aria-label="编码字符检查"]')!;
    expect(view.textContent).toContain('不代表通过 EPUB 验证');
    const rows = [...view.querySelectorAll('li')];
    expect(rows).toHaveLength(2);
    expect(rows[0].querySelector('code')?.textContent).toBe('U+000B');
    expect(rows[0].textContent).toContain('码点列 3');
    expect(rows[1].querySelector('code')?.textContent).toBe('U+FFFE');
    expect(rows[1].textContent).toContain('码点列 5');
    expect(view.textContent).not.toMatch(/[\u000B\uFFFE]/u);
    expect(JSON.stringify(chapter)).toBe(snapshot);
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

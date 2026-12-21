// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { DiffViewer } from '../components/DiffViewer';
import { StudioProvider } from '../state/store';
import type { ChapterDto } from '../types';

it('reviews only exact likely CJK punctuation without rewriting or carrying stale candidates', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const chapter: ChapterDto = { id: 'one', title: 'One', word_count: 0, blocks: [
    { kind: 'paragraph', text: 'https://example.invalid/\u5c71,\u8def' },
    { kind: 'paragraph', text: '\u503c 3.14 \u4e0e \u5c0f\u660e@example.invalid' },
    { kind: 'paragraph', text: '\`\u53d8\u91cf.\u5c5e\u6027\`' },
    { kind: 'paragraph', text: '\u{1F319}\u5c71\u8def,\u8f6c\u5f2f.' },
  ] };
  const oldBytes = JSON.stringify(chapter);
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const shown = () => host.querySelector('[aria-label="\u4e2d\u6587\u6807\u70b9\u5efa\u8bae"]');
  const show = (draft: ChapterDto) => act(() => root.render(h(StudioProvider, {
    children: h(DiffViewer, { chapter: draft, originalChapter: chapter }),
  })));
  try {
    await show(chapter);
    expect(shown()).toBeNull();
    const request = [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === '\u68c0\u67e5\u4e2d\u6587\u6807\u70b9')!;
    expect(request).toBeDefined();
    await act(() => request.click());
    const rows = [...shown()!.querySelectorAll('li')].map(node => node.textContent);
    expect(rows).toHaveLength(2);
    expect(rows[0]).toContain('\u7b2c 4 \u5757 / \u5b57\u7b26 4');
    expect(rows[0]).toContain(', \u2192 \uff0c');
    expect(rows[1]).toContain('. \u2192 \u3002');
    expect(JSON.stringify(chapter)).toBe(oldBytes);
    expect(host.querySelector('ins, del')).toBeNull();
    await show({ ...chapter });
    expect(shown()).toBeNull();
    expect(JSON.stringify(chapter)).toBe(oldBytes);
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

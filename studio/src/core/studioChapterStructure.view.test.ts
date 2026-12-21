// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { App } from '../App';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst, ChapterDto } from '../types';

const title = '同名章节';
const context: ChapterDto = { id: 'other', title: '另一个章节', blocks: [], word_count: 0 };
const baselineChapter: ChapterDto = {
  id: 'gate', title, word_count: 0, blocks: [
    { kind: 'heading', level: 1, text: '照夜' },
    { kind: 'quote', text: '<b>同一句</b>' },
    { kind: 'separator', text: '' },
  ],
};
const revisedChapter: ChapterDto = {
  ...baselineChapter, blocks: [
    { kind: 'heading', level: 2, text: '照夜' },
    { kind: 'separator', text: '' },
    { kind: 'paragraph', text: '<b>同一句</b>' },
  ],
};
const book = (...chapters: ChapterDto[]): BookAst => ({
  title: 'Proof fixture', chapters, total_blocks: 0, word_count: 0, source_kind: 'txt',
});

it.each(['exact', 'unpaired', 'duplicate baseline', 'duplicate current', 'block limit', 'text limit'] as const)(
  'shows a read-only structure proof only for a safe exact chapter pair: %s', async scenario => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prior = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    const before = book({
      ...baselineChapter,
      id: scenario === 'unpaired' ? 'unrelated' : baselineChapter.id,
    }, context);
    if (scenario === 'duplicate baseline') before.chapters.push(baselineChapter);
    const after = book({
      ...revisedChapter,
      blocks: scenario === 'block limit' ? Array.from({ length: 161 }, (): ChapterDto['blocks'][number] => ({ kind: 'separator', text: '' }))
        : scenario === 'text limit' ? [{ kind: 'paragraph', text: '长'.repeat(32_001) }] : revisedChapter.blocks,
    }, context);
    if (scenario === 'duplicate current') after.chapters.push(revisedChapter);
    let latestAst: BookAst | null = null;
    let latestBaseline: BookAst | null = null;
    function Harness() {
      const { loadAst, setAst, setMode, ast, original } = useStudio();
      latestAst = ast;
      latestBaseline = original;
      return h('div', null,
        h('button', { id: 'load-pair', onClick: () => { setMode('studio'); loadAst(before); setAst(after); } }),
        h(App));
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const inspector = () => host.querySelector('.abf-col.inspector')!;
    const proof = () => inspector().querySelector('[aria-label="章节结构对照"]');
    const button = () => [...inspector().querySelectorAll('button')].find(node => node.textContent === '对照章节结构');
    try {
      await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(() => host.querySelector<HTMLButtonElement>('#load-pair')!.click());
      const originalLive = latestAst;
      const originalBaseline = latestBaseline;
      expect(proof()).toBeNull();
      if (scenario === 'unpaired' || scenario.startsWith('duplicate')) {
        expect(button()).toBeUndefined();
        return;
      }
      expect(button()).toBeDefined();
      await act(() => button()!.click());
      expect(proof()).not.toBeNull();
      const original = proof()!.querySelector('[aria-label="原稿"]');
      const current = proof()!.querySelector('[aria-label="当前稿"]');
      if (scenario !== 'exact') {
        expect(proof()?.querySelector('[role="status"]')?.textContent).toContain('超出结构对照范围');
        expect(original).toBeNull();
        expect(current).toBeNull();
      } else {
        expect(inspector().querySelector('.abf-diff-body')).toBeNull();
        expect(original?.querySelector('li')?.textContent).toContain('标题 H1');
        expect(current?.querySelector('li')?.textContent).toContain('标题 H2');
        expect(original?.querySelectorAll('li > :last-child')[1].tagName).toBe('BLOCKQUOTE');
        expect(current?.querySelectorAll('li > :last-child')[1].tagName).toBe('HR');
        expect(original?.querySelectorAll('li > :last-child')[2].tagName).toBe('HR');
        expect(current?.querySelectorAll('li > :last-child')[2].tagName).toBe('P');
        expect(current?.textContent).toContain('<b>同一句</b>');
        expect(proof()!.querySelector('b')).toBeNull();
        const select = (name: string) => [...host.querySelectorAll<HTMLButtonElement>('.abf-tree-title')]
          .find(node => node.textContent === name)!.click();
        await act(() => select(context.title));
        expect(proof()).toBeNull();
        await act(() => select(title));
        expect(proof()).toBeNull();
      }
      expect(latestAst).toBe(originalLive);
      expect(latestBaseline).toBe(originalBaseline);
    } finally {
      await act(() => root.unmount());
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    }
  },
);

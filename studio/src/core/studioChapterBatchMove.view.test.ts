// @vitest-environment jsdom
import { act, createElement as h, useLayoutEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { prepareStudioChapterBatchMove } from './studioChapterBatchMove';

const fixture: BookAst = { title: 'Batch', source_kind: 'txt', total_blocks: 5, word_count: 5,
  chapters: ['A', 'B', 'C', 'D', 'E'].map(id => ({
    id, title: 'Chapter ' + id, word_count: 1, blocks: [{ kind: 'paragraph', text: id }],
  })),
};

it('rejects ambiguous IDs, no-ops, chosen anchor, missing IDs and invalid selection sizes', () => {
  const move = (selected: string[], after: string, source = fixture) =>
    prepareStudioChapterBatchMove(source, { selected, after });
  expect(move(['C', 'B'], 'A')).toBeNull();
  expect(move(['C', 'B'], 'B')).toBeNull();
  expect(move(['C', 'C'], 'B')).toBeNull();
  expect(move(['C', 'Z'], 'B')).toBeNull();
  expect(move(['A', 'C'], 'Z')).toBeNull();
  expect(move(['C'], 'D')).toBeNull();
  expect(move(['A', 'B', 'C', 'D', 'E'], 'Z')).toBeNull();
  expect(move(['A', 'C'], 'D', { ...fixture, chapters: [...fixture.chapters, fixture.chapters[4]] })).toBeNull();
});

it('previews noncontiguous chapters in manuscript order and atomically applies, undoes or withholds stale moves', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const changes: BookAst[] = [];
  function Harness() {
    const studio = useStudio();
    useLayoutEffect(() => { if (studio.ast) changes.push(studio.ast); }, [studio.ast]);
    return h('div', null,
      h('button', { id: 'seed', onClick: () => studio.loadAst(fixture) }),
      h('button', { id: 'modify', onClick: () => studio.updateBlockText('C', 0, 'manual') }),
      h(StudioMode));
  }
  const button = (text: string) => [...host.querySelectorAll('button')].find(node => node.textContent === text);
  const last = () => changes[changes.length - 1];
  async function preview() {
    await act(() => button('批量移动章节')!.click());
    const group = host.querySelector('section[aria-label="批量移动章节"]')!;
    const boxes = group.querySelectorAll<HTMLInputElement>('input[type="checkbox"]');
    await act(() => boxes[3].click());
    await act(() => boxes[1].click());
    await act(() => {
      const anchor = group.querySelector('select')!;
      anchor.value = 'E';
      anchor.dispatchEvent(new Event('change', { bubbles: true }));
    });
    await act(() => button('预览章节新顺序')!.click());
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = last();
    await preview();
    const rows = host.querySelectorAll('[aria-label="章节新顺序"] li');
    expect([...rows].map(row => row.textContent)).toEqual([
      'Chapter A', 'Chapter C', 'Chapter E（目标位置）', 'Chapter B（移动）', 'Chapter D（移动）',
    ]);
    expect(last()).toBe(original);
    await act(() => button('取消批量移动')!.click());
    expect(button('确认批量移动')).toBeUndefined();
    await preview();
    await act(() => button('确认批量移动')!.click());
    expect(changes).toHaveLength(2);
    expect(last().chapters).toEqual([0, 2, 4, 1, 3].map(i => original.chapters[i]));
    expect(last().chapters[3]).toBe(original.chapters[1]);
    expect(last().total_blocks).toBe(original.total_blocks);
    expect(last().word_count).toBe(original.word_count);
    await act(() => button('撤销批量移动')!.click());
    expect(last()).toBe(original);
    expect(button('撤销批量移动')).toBeUndefined();
    await preview();
    await act(() => host.querySelector<HTMLButtonElement>('#modify')!.click());
    expect(button('确认批量移动')).toBeUndefined();
    expect(last().chapters.map(ch => ch.id)).toEqual(['A', 'B', 'C', 'D', 'E']);
    expect(last().chapters[2].blocks[0].text).toBe('manual');
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

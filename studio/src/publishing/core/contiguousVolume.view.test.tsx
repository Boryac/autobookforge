// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { LayoutContext } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { contiguousVolumePlan } from './volumes';
import type { BookAst } from '../types';

const fixture: BookAst = {
  title: 'Volume ordering', source_kind: 'md', total_blocks: 6, word_count: 60,
  chapters: ['a', 'b', 'c', 'd', 'e', 'f'].map(id => ({
    id, title: id.toUpperCase(), word_count: 10, blocks: [{ kind: 'paragraph', text: 'Original ' + id }],
  })),
  studio_volumes: [{ id: 'one', name: 'One', chapter_ids: ['f', 'b', 'd'] },
    { id: 'two', name: 'Two', chapter_ids: ['c', 'e'] }],
};

it('previews exact moves for one volume, applies once, preserves text and membership, and can undo', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const apply = vi.spyOn(api, 'structureEdit');
  function Harness() {
    const { ast, original, setAst, loadAst, setLang } = useStudio();
    useEffect(() => { loadAst(fixture); setLang('en'); }, [loadAst, setLang]);
    return <><LayoutContext /><output id="current">{JSON.stringify(ast)}</output><output id="original">{JSON.stringify(original)}</output>
      <button type="button" onClick={() => ast && setAst({ ...ast, title: 'Changed after review' })}>Change draft</button></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const click = (node: HTMLButtonElement) => act(async () => { node.click(); });
  const button = (text: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === text);
  const review = () => host.querySelector<HTMLButtonElement>('button[aria-label="Review contiguous order: One"]')!;
  const model = (): BookAst => JSON.parse(host.querySelector('#current')!.textContent!);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const first = model();
    const original = host.querySelector('#original')!.textContent;
    await click(review());
    expect(host.textContent).toContain('D: 4 → 3');
    expect(host.textContent).toContain('F: 6 → 4');
    expect(model()).toEqual(first);
    expect(apply).not.toHaveBeenCalled();
    await click(button('Change draft')!);
    expect(host.textContent).toContain('The draft changed. Review the order again.');
    expect(button('Apply order to draft')).toBeUndefined();
    await click(review());
    await click(button('Apply order to draft')!);
    for (let i = 0; i < 40 && model().chapters[2].id !== 'd'; i++) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(apply).toHaveBeenCalledTimes(1);
    expect(model().chapters.map(ch => ch.id)).toEqual(['a', 'b', 'd', 'f', 'c', 'e']);
    expect(model().chapters.map(ch => ch.id).filter(id => !['b', 'd', 'f'].includes(id))).toEqual(['a', 'c', 'e']);
    expect(model().chapters).toEqual(['a', 'b', 'd', 'f', 'c', 'e'].map(id => first.chapters.find(ch => ch.id === id)));
    expect(model().studio_volumes).toEqual(first.studio_volumes);
    expect(host.querySelector('#original')!.textContent).toBe(original);
    await click(button('Undo outline change')!);
    expect(model()).toEqual({ ...first, title: 'Changed after review' });
  } finally {
    await act(() => root.unmount());
    host.remove();
    apply.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

it('holds unavailable or non-unique membership instead of guessing', () => {
  expect(contiguousVolumePlan(fixture, 'missing')).toEqual({ status: 'invalid' });
  expect(contiguousVolumePlan({ ...fixture, chapters: [...fixture.chapters, fixture.chapters[1]] }, 'one')).toEqual({ status: 'invalid' });
  const [one, two] = fixture.studio_volumes!;
  expect(contiguousVolumePlan({ ...fixture, studio_volumes: [one, { ...two, chapter_ids: ['b'] }] }, 'one')).toEqual({ status: 'invalid' });
  expect(contiguousVolumePlan({ ...fixture, studio_volumes: [{ ...one, chapter_ids: ['b', 'c'] }] }, 'one')).toEqual({ status: 'unchanged' });
});

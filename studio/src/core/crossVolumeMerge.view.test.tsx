// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { LayoutContext } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { mergeVolumeScope } from './volumes';
import type { BookAst } from '../types';

const fixture: BookAst = { title: 'Volume fixture', source_kind: 'txt', word_count: 2, total_blocks: 2, chapters: [
  { id: 'a', title: 'Alpha', word_count: 1, blocks: [{ kind: 'paragraph', text: 'First original' }] },
  { id: 'b', title: 'Beta', word_count: 1, blocks: [{ kind: 'paragraph', text: 'Second original' }] },
], studio_volumes: [{ id: 'left', name: 'Left volume', chapter_ids: ['a'] }, { id: 'right', name: 'Right volume', chapter_ids: ['b'] }] };

it('does not merge across volumes and accepts explicit reassignment from the existing outline', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const edit = vi.spyOn(api, 'structureEdit');
  function Harness() {
    const { ast, original, loadAst, setLang } = useStudio();
    useEffect(() => { loadAst(fixture); setLang('en'); }, [loadAst, setLang]);
    return <><LayoutContext />
      <output id="draft">{JSON.stringify(ast)}</output><output id="orig">{JSON.stringify(original)}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const model = (): BookAst => JSON.parse(host.querySelector('#draft')!.textContent!);
  const merge = () => act(async () => { (host.querySelectorAll('.ir-chapter .ir-actions button')[3] as HTMLButtonElement).click(); });
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    const preserved = host.querySelector('#orig')!.textContent;
    const before = model();
    await merge();
    expect(host.querySelector('[role="alert"]')?.textContent).toContain('First chapter: Left volume; next chapter: Right volume.');
    expect(edit).not.toHaveBeenCalled();
    expect(model()).toEqual(before);
    await act(() => {
      [...host.querySelectorAll<HTMLButtonElement>('.ir-chapter-open')].find(node => node.textContent === 'Beta')!.click();
    });
    const scopePicker = host.querySelector<HTMLSelectElement>('select[id$="-assign"]')!;
    await act(() => {
      scopePicker.value = 'left';
      scopePicker.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(host.querySelector('[role="alert"]')).toBeNull();
    const aligned = model();
    expect(aligned.studio_volumes?.map(volume => volume.chapter_ids)).toEqual([['a', 'b'], []]);

    await merge();
    for (let i = 0; i < 40 && model().chapters.length !== 1; i++) await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    expect(edit).toHaveBeenCalledTimes(1);
    expect(model().chapters[0].blocks).toEqual(fixture.chapters.flatMap(ch => ch.blocks));
    expect(model().studio_volumes?.map(volume => volume.chapter_ids)).toEqual([['a'], []]);
    await act(() => [...host.querySelectorAll('button')].find(node => node.textContent === 'Undo outline change')!.click());
    expect(model()).toEqual(aligned);
    expect(host.querySelector('#orig')!.textContent).toBe(preserved);
  } finally {
    await act(async () => { root.unmount(); });
    host.remove();
    edit.mockRestore();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('preserves direct unassigned merges but holds assigned/unassigned and ambiguous ownership', () => {
  const [left, right] = fixture.studio_volumes!;
  expect(mergeVolumeScope([], 'a', 'b')).toEqual({ status: 'same' });
  expect(mergeVolumeScope([left], 'a', 'b')).toEqual({ status: 'different', first: 'Left volume', next: null });
  expect(mergeVolumeScope([left, { ...right, chapter_ids: ['b', 'a'] }], 'a', 'b')).toEqual({ status: 'ambiguous' });
  expect(mergeVolumeScope([left, { ...right, id: left.id }], 'a', 'b')).toEqual({ status: 'ambiguous' });
});

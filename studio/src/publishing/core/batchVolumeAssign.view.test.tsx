// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { LayoutContext } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { assignVolumeSelection } from './volumes';
import type { BookAst } from '../types';

const fixture: BookAst = { title: 'Volumes', source_kind: 'txt', total_blocks: 4, word_count: 4,
  chapters: ['a', 'b', 'c', 'd'].map(id => ({id, title: id.toUpperCase(), word_count: 1, blocks: [{ kind: 'paragraph', text: 'Original ' + id }]})),
  studio_volumes: [{ id: 'one', name: 'One', chapter_ids: ['a', 'b'] }, { id: 'two', name: 'Two', chapter_ids: ['d'] }],
};

it('assigns only the currently selected stable chapters in one explicit, undoable draft update', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const native = vi.spyOn(api, 'structureEdit');
  function Harness() {
    const { ast, original, loadAst, setLang } = useStudio();
    useEffect(() => { loadAst(fixture); setLang('en'); }, [loadAst, setLang]);
    return <><LayoutContext /><output id="assigned">{JSON.stringify(ast)}</output><output id="source">{JSON.stringify(original)}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const model = (): BookAst => JSON.parse(host.querySelector('#assigned')!.textContent!);
  const button = (label: string) => [...host.querySelectorAll('button')].find(b => b.textContent?.trim() === label)!;
  const check = (label: string) => act(() => host.querySelector<HTMLInputElement>(`input[aria-label="Select ${label}"]`)!.click());
  const target = () => host.querySelector<HTMLSelectElement>('select:has(option[value="volume:two"])')!;
  const choose = (value: string) => act(() => {
    target().value = value;
    target().dispatchEvent(new Event('change', { bubbles: true }));
  });
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    const first = model();
    const original = host.querySelector('#source')!.textContent;
    await act(() => button('Reorder selection').click());
    await check('A');
    await check('C');
    expect(button('Apply volume assignment').disabled).toBe(true);
    await choose('volume:two');
    expect(host.textContent).toContain('2 chapters will change volume membership');
    expect(model()).toEqual(first);
    await check('D');
    expect(target().value).toBe('');
    expect(button('Apply volume assignment').disabled).toBe(true);
    await check('D');
    await choose('volume:two');
    await act(() => button('Apply volume assignment').click());
    expect(model().studio_volumes?.map(v => v.chapter_ids)).toEqual([['b'], ['d', 'a', 'c']]);
    expect(model().chapters).toEqual(first.chapters);
    expect(host.querySelector('#source')!.textContent).toBe(original);
    expect(native).not.toHaveBeenCalled();
    await act(() => button('Undo outline change').click());
    expect(model()).toEqual(first);

    await choose('volume:');
    await act(() => button('Apply volume assignment').click());
    expect(model().studio_volumes?.map(v => v.chapter_ids)).toEqual([['b'], ['d']]);
    expect(model().chapters).toEqual(first.chapters);
    expect(native).not.toHaveBeenCalled();
  } finally {
    await act(async () => { root.unmount(); });
    scope.IS_REACT_ACT_ENVIRONMENT = false;
    host.remove();
    native.mockRestore();
  }
});

it('refuses unknown chapter/volume identities and ambiguous memberships without a partial assignment', () => {
  expect(assignVolumeSelection(fixture, new Set(['a', 'absent']), 'two')).toEqual({ status: 'invalid' });
  expect(assignVolumeSelection(fixture, new Set(['a', 'b']), 'absent')).toEqual({ status: 'invalid' });
  const ambiguous = { ...fixture, studio_volumes: [...fixture.studio_volumes!, { id: 'three', name: 'Three', chapter_ids: ['a'] }] };
  expect(assignVolumeSelection(ambiguous, new Set(['a', 'b']), 'two')).toEqual({ status: 'invalid' });
  expect(assignVolumeSelection(fixture, new Set(['a', 'b']), 'one')).toEqual({ status: 'unchanged' });
});

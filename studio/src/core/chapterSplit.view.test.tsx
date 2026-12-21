// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { LayoutContext } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

it('requires an explicit safe split point, blocks a separated note, protects stale drafts, and undoes exact slices', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const fixture: BookAst = { title: 'Split fixture', source_kind: 'md', total_blocks: 4, word_count: 0, chapters: [
    { id: 'fixed', title: 'Original chapter', word_count: 0, blocks: [
      { kind: 'paragraph', text: 'Reference [^1].' }, { kind: 'heading', text: 'Middle heading', level: 2 },
      { kind: 'paragraph', text: '[^1] Note retained' }, { kind: 'paragraph', text: 'Continuation text' },
    ] },
  ], studio_volumes: [{ id: 'volume-1', name: 'Volume', chapter_ids: ['fixed'] }] };
  const apply = vi.spyOn(api, 'structureEdit');
  function Harness() {
    const { ast, original, loadAst, setAst, setLang } = useStudio();
    useEffect(() => { loadAst(fixture); setLang('en'); }, [loadAst, setLang]);
    return <><LayoutContext /><button onClick={() => ast && setAst({...ast, title:'Unrelated edit'})}>Edit while reviewing</button>
      <output id="current-split">{JSON.stringify(ast)}</output><output id="source-split">{JSON.stringify(original)}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const model = (): BookAst => JSON.parse(host.querySelector('#current-split')!.textContent!);
  const source = () => host.querySelector('#source-split')?.textContent;
  const button = (name: string) => [...host.querySelectorAll('button')].find(b => b.textContent?.trim() === name)!;
  const form = () => host.querySelector<HTMLFormElement>('[aria-label="Preview chapter split"]');
  const begin = () => act(() => { (host.querySelectorAll('.ir-actions button')[4] as HTMLButtonElement).click(); });
  const choose = (n: string) => act(() => {
    const input = form()!.querySelector('input')!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, n);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    const base = source();
    await begin();
    expect(form()!.querySelector('input')?.value).toBe('');
    expect(button('Apply split').disabled).toBe(true);
    await choose('1');
    expect(form()!.querySelector('[role="alert"]')?.textContent).toContain('separate a note and its reference');
    expect(button('Apply split').disabled).toBe(true);
    await act(() => button('Apply split').click());
    expect(apply).not.toHaveBeenCalled();
    await act(() => button('Cancel split').click());
    expect(form()).toBeNull();
    expect(document.activeElement?.textContent).toBe('Original chapter');

    await begin();
    await choose('3');
    expect(form()!.textContent).toContain('First chapter: 3 blocks. Continuation: 1 blocks.');
    expect(form()!.textContent).toContain('Continuation text');
    await act(() => button('Edit while reviewing').click());
    expect(form()).toBeNull();
    expect(apply).not.toHaveBeenCalled();

    await begin();
    await choose('3');
    await act(async () => { button('Apply split').click(); });
    for (let i = 0; i < 40 && model().chapters.length !== 2; i++) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(apply).toHaveBeenCalledTimes(1);
    expect(apply).toHaveBeenCalledWith(expect.objectContaining({ title: 'Unrelated edit' }), { kind:'split', index:0, at_block:3 });
    const [left, right] = model().chapters;
    expect(left.blocks).toEqual(fixture.chapters[0].blocks.slice(0, 3));
    expect(right.blocks).toEqual(fixture.chapters[0].blocks.slice(3));
    expect(left.id).toBe('fixed');
    expect(right.id).not.toBe(left.id);
    expect(model().studio_volumes?.[0].chapter_ids).toEqual([left.id, right.id]);
    await act(() => button('Undo outline change').click());
    expect(model().chapters.map(c => c.blocks)).toEqual(fixture.chapters.map(c => c.blocks));
    expect(source()).toBe(base);
  } finally {
    await act(async () => { root.unmount(); });
    host.remove();
    apply.mockRestore();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

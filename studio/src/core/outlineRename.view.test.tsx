// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { LayoutContext } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

it('does not save on blur, discards stale ordinal edits, and explicitly renames the exact chapter', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const fixture: BookAst = { title: 'Rename fixture', source_kind: 'txt', word_count: 0, total_blocks: 0,
    chapters: [{ id: 'a', title: 'Alpha', word_count: 0, blocks: [] }, { id: 'b', title: 'Beta', word_count: 0, blocks: [] }] };
  const request = vi.spyOn(api, 'structureEdit');
  function Harness() {
    const { ast, original, loadAst, setAst, setLang } = useStudio();
    useEffect(() => { loadAst(fixture); setLang('en'); }, [loadAst, setLang]);
    return <><LayoutContext />
      <button onClick={() => ast && setAst({ ...ast, chapters: [...ast.chapters].reverse() })}>Intervening reorder</button>
      <output id="live">{ast?.chapters.map(c => c.title).join(',')}</output>
      <output id="orig">{original?.chapters.map(c => c.title).join(',')}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const original = () => host.querySelector('#orig')?.textContent;
  const live = () => host.querySelector('#live')?.textContent;
  const field = () => host.querySelector<HTMLInputElement>('input.ir-rename');
  const begin = (title: string) => act(() => {
    const row = [...host.querySelectorAll('.ir-chapter')].find(r => r.querySelector('.ir-chapter-open')?.textContent === title)!;
    const rename = [...row.querySelectorAll('.ir-actions button')][2] as HTMLButtonElement;
    rename.click();
  });
  const type = (title: string) => act(() => {
    const input = field()!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, title);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  const key = (name: string, opt: KeyboardEventInit = {}) => act(async () => {
    field()!.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...opt }));
  });
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    await begin('Beta');
    expect(document.activeElement).toBe(field());
    await type('Unsaved beta');
    await act(() => field()!.blur());
    expect(request).not.toHaveBeenCalled();
    expect(field()?.value).toBe('Unsaved beta');
    await key('Escape');
    expect(document.activeElement?.textContent).toBe('Beta');
    expect(live()).toBe('Alpha,Beta');

    await begin('Beta');
    await type('Do not write to another chapter');
    await act(() => [...host.querySelectorAll('button')].find(b => b.textContent === 'Intervening reorder')!.click());
    expect(field()).toBeNull();
    expect(document.activeElement?.textContent).toBe('Beta');
    expect(request).not.toHaveBeenCalled();
    expect(live()).toBe('Beta,Alpha');

    await begin('Beta');
    await type('Reviewed beta');
    await key('Enter', { isComposing: true });
    expect(request).not.toHaveBeenCalled();
    await key('Enter');
    expect(request).toHaveBeenCalledTimes(1);
    expect(request).toHaveBeenCalledWith(expect.objectContaining({ chapters: [fixture.chapters[1], fixture.chapters[0]] }),
      { kind: 'rename', index: 0, title: 'Reviewed beta' });
    for (let i = 0; i < 40 && live() !== 'Reviewed beta,Alpha'; i++) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(live()).toBe('Reviewed beta,Alpha');
    expect(original()).toBe('Alpha,Beta');
  } finally {
    await act(async () => { root.unmount(); });
    host.remove();
    request.mockRestore();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

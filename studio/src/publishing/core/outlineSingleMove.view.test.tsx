// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import { LayoutContext } from '../components/views/LayoutStudio';
import { outlineSingleMovePreview } from './outline';
import type { BookAst } from '../types';

const sample: BookAst = {
  title: 'Draft with repeated chapter titles', source_kind: 'md', total_blocks: 4, word_count: 20,
  chapters: ['a', 'b', 'c', 'd'].map(id => ({
    id, title: id === 'a' || id === 'b' ? 'Repeated title' : id.toUpperCase(),
    blocks: [{ kind: 'paragraph', text: `Text${id}` }], word_count: 5,
  })),
  studio_volumes: [{ id: 'vol-1', name: 'Shared volume', chapter_ids: ['a', 'b'] }],
};

it('holds stale drag coordinates and previews exact same-title moves for both drag and keyboard', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const edit = vi.spyOn(api, 'structureEdit');
  function Harness() {
    const { ast, original, loadAst, setAst, setLayout, setLang } = useStudio();
    useEffect(() => { setLang('en'); loadAst(sample); }, [loadAst, setLang]);
    return <><LayoutContext />
      <button id="edit-working-order" onClick={() => {
        if (!ast) return;
        setAst({ ...ast, chapters: [ast.chapters[2], ast.chapters[0], ast.chapters[1], ast.chapters[3]] });
        setLayout({ chapterIdx: 1 });
      }}>Intervening order edit</button>
      <output id="outline-actual">{JSON.stringify(ast)}</output>
      <output id="outline-original">{JSON.stringify(original)}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const model = (): BookAst => JSON.parse(host.querySelector('#outline-actual')!.textContent!);
  const nodes = () => host.querySelectorAll<HTMLDivElement>('.ir-chapter');
  const preview = () => host.querySelector('#outline-reorder-preview');
  const button = (title: string) => [...host.querySelectorAll('button')].find(item => item.textContent?.trim() === title);
  const click = (element: HTMLButtonElement) => act(async () => { element.click(); });
  const drag = (type: string, element: HTMLElement) => act(() => {
    const event = new Event(type, { bubbles: true, cancelable: true });
    Object.defineProperty(event, 'dataTransfer', { value: { setData: vi.fn(), effectAllowed: 'none' } });
    element.dispatchEvent(event);
  });
  async function waitOrder(expected: string) {
    for (let i = 0; i < 40 && model().chapters.map(chapter => chapter.id).join('') !== expected; i++) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 20)); });
    }
    expect(model().chapters.map(chapter => chapter.id).join('')).toBe(expected);
  }
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const original = host.querySelector('#outline-original')!.textContent;
    await drag('dragstart', nodes()[0]);
    await click(host.querySelector<HTMLButtonElement>('#edit-working-order')!);
    await drag('drop', nodes()[3]);
    expect(preview()).toBeNull();
    expect(edit).not.toHaveBeenCalled();
    await waitOrder('cabd');
    const current = model();

    // Move Down by keyboard-equivalent button stays in preview until confirmed.
    const keyboard = nodes()[1].querySelector<HTMLButtonElement>('button[aria-label="Move Down"]')!;
    keyboard.focus();
    await click(keyboard);
    expect(preview()?.textContent).toContain('Repeated title (a)');
    expect(preview()?.textContent).toContain('Repeated title (b)');
    expect(document.activeElement).toBe(preview());
    await act(() => { preview()!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); });
    expect(preview()).toBeNull();
    expect(document.activeElement).toBe(keyboard);
    expect(edit).not.toHaveBeenCalled();

    await drag('dragstart', nodes()[1]);
    await drag('dragover', nodes()[3]);
    await drag('drop', nodes()[3]);
    expect(preview()?.textContent).toContain('Shared volume');
    expect(preview()?.textContent).toContain('Repeated title (a)');
    expect(preview()?.textContent).toContain('Repeated title (b): 3 → 2');
    expect(preview()?.textContent).toContain('Selected');
    expect(edit).not.toHaveBeenCalled();
    expect(model()).toEqual(current);
    await click(button('Confirm move')!);
    await waitOrder('cbda');
    expect(edit).toHaveBeenCalledTimes(1);
    expect(edit.mock.calls[0][1]).toEqual({ kind: 'reorder', chapter_ids: ['c', 'b', 'd', 'a'] });
    expect(model().studio_volumes).toEqual(current.studio_volumes);
    expect(model().chapters.map(chapter => chapter.blocks[0].text)).toEqual(['Textc', 'Textb', 'Textd', 'Texta']);
    expect(host.querySelector('#outline-original')!.textContent).toBe(original);
    expect(nodes()[3].querySelector('[aria-current="true"]')).not.toBeNull();
    await click(button('Undo outline change')!);
    expect(model()).toEqual(current);
  } finally {
    await act(() => root.unmount());
    edit.mockRestore();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

it('refuses missing or ambiguous endpoint identity without changing the draft', () => {
  expect(outlineSingleMovePreview(sample, 'a', 'absent')).toBeNull();
  expect(outlineSingleMovePreview(sample, 'b', 'b')).toBeNull();
  expect(outlineSingleMovePreview({ ...sample, chapters: [sample.chapters[0], sample.chapters[0]] }, 'a', 'b')).toBeNull();
});


it('does not commit a deferred outline edit after navigating away from the owning Layout', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const actual = api.structureEdit;
  let finish!: () => Promise<void>;
  const edit = vi.spyOn(api, 'structureEdit').mockImplementationOnce((draft, choice) => new Promise(resolve => {
    finish = async () => resolve(await actual(draft, choice));
  }));
  function Harness() {
    const { ast, loadAst, setView, view, setLang } = useStudio();
    useEffect(() => { setLang('en'); loadAst(sample); setView('layout'); }, [loadAst, setLang, setView]);
    return <>
      <button onClick={() => setView('overview')}>Leave layout</button>
      <button onClick={() => setView('layout')}>Return layout</button>
      {view === 'layout' && <LayoutContext />}
      <output id="outline-order">{ast?.chapters.map(ch => ch.id).join('')}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label);
  const move = () => host.querySelector<HTMLButtonElement>('.ir-chapter button[aria-label="Move Down"]')!;
  const click = (element: HTMLButtonElement) => act(async () => element.click());
  const order = () => host.querySelector('#outline-order')?.textContent;
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    await click(move());
    await click(button('Confirm move')!);
    expect(edit.mock.calls[0][1]).toEqual({ kind: 'reorder', chapter_ids: ['b', 'a', 'c', 'd'] });
    expect(order()).toBe('abcd');
    await click(button('Leave layout')!);
    await click(button('Return layout')!);
    await act(finish);
    expect(order()).toBe('abcd');
    expect(button('Undo outline change')).toBeUndefined();

    await click(move());
    await click(button('Confirm move')!);
    expect(order()).toBe('bacd');
    await click(button('Undo outline change')!);
    expect(order()).toBe('abcd');
  } finally {
    await act(async () => root.unmount());
    edit.mockRestore();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

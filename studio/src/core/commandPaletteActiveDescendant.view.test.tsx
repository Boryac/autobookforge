// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { CommandPalette } from '../components/CommandPalette';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';
import { mockSearchReplace } from './editing';

const book: BookAst = {
  title: 'Command fixture', source_kind: 'txt', total_blocks: 1, word_count: 1,
  chapters: [{ id: 'fixture', title: 'Source text only', word_count: 1,
    blocks: [{ kind: 'paragraph', text: 'unusual-command-palette-witness' }] }],
};

it('announces stable visible command options while the combobox keeps focus, not stale or text options', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const search = vi.spyOn(api, 'searchReplace').mockImplementation(async (ast, req) => mockSearchReplace(ast, req));
  const close = vi.fn();
  function Harness({ open }: { open: boolean }) {
    const { loadAst, setLang } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); }, [loadAst, setLang]);
    return <CommandPalette open={open} onClose={close} />;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const render = (open: boolean) => act(() => root.render(<StudioProvider><Harness open={open} /></StudioProvider>));
  const field = () => host.querySelector<HTMLInputElement>('[role="combobox"][id="cmd-input"]')!;
  const referred = () => field().getAttribute('aria-activedescendant');
  const assertReferred = () => {
    const id = referred();
    expect(id).toBeTruthy();
    const option = document.getElementById(id!);
    expect(field().closest('[role="dialog"]')?.querySelector('[role="listbox"]')?.contains(option)).toBe(true);
    expect(option?.getAttribute('role')).toBe('option');
    expect(option?.getAttribute('aria-selected')).toBe('true');
    expect(document.activeElement).toBe(field());
    return id;
  };
  const arrow = (key: string) => act(() => { field().dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })); });
  const setInput = (value: string) => act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field(), value);
    field().dispatchEvent(new Event('input', { bubbles: true }));
  });
  const until = async (ready: () => boolean) => {
    for (let i = 0; i < 40 && !ready(); i++) await act(async () => { await new Promise(resolve => setTimeout(resolve, 20)); });
    expect(ready()).toBe(true);
  };
  try {
    await render(true);
    await until(() => document.activeElement === field());
    const first = assertReferred();
    await arrow('ArrowDown');
    expect(assertReferred()).not.toBe(first);
    await arrow('ArrowUp');
    expect(assertReferred()).toBe(first);
    expect(close).not.toHaveBeenCalled();

    await setInput('unusual-command-palette-witness');
    expect(referred()).toBeNull();
    await until(() => Boolean(host.querySelector('[role="option"] mark')));
    expect(host.querySelector('[role="option"]')?.getAttribute('aria-selected')).toBe('true');
    expect(referred()).toBeNull();
    expect(document.activeElement).toBe(field());

    const mode = [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === 'Replace')!;
    await act(() => mode.click());
    expect(mode.getAttribute('aria-pressed')).toBe('true');
    expect(referred()).toBeNull();
    await act(() => mode.click());
    await setInput('');
    expect(assertReferred()).toBe(first);
    await render(false);
    expect(referred()).toBeNull();
    expect(field().getAttribute('aria-expanded')).toBe('false');
  } finally {
    await act(() => root.unmount());
    host.remove();
    search.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

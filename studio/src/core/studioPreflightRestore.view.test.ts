// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

const preflight = vi.hoisted(() => vi.fn());
vi.mock('../ipc', () => ({ api: { preflight }, isTauri: () => false }));

it('requires a fresh preflight after confirming restoration of the original manuscript', async () => {
  const environment = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = environment.IS_REACT_ACT_ENVIRONMENT;
  environment.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const book: BookAst = {
    title: '原稿', source_kind: 'txt', word_count: 2, total_blocks: 1,
    chapters: [{ id: 'chapter', title: '第一章', word_count: 2, blocks: [{ kind: 'paragraph', text: '正文' }] }],
  };
  preflight.mockReset().mockResolvedValue({ ready: true, summary: { errors: 0, warns: 0, ok: 1 },
    checks: [{ id: 'fixture', severity: 'ok', label: 'fixture', detail: 'exact preflight detail' }] });
  function Harness() {
    const { loadAst, setMode, ast, original } = useStudio();
    return h('div', null,
      h('button', { onClick: () => { loadAst(book); setMode('studio'); } }, 'Load fixture'),
      h(StudioMode),
      h('span', { id: 'draft' }, ast === original ? 'original' : 'edited'));
  }
  const click = (button: HTMLButtonElement) => act(async () => { button.click(); });
  const namedButton = (text: string) => [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === text)!;
  const status = () => host.querySelector('.abf-preflight [role="status"]')?.textContent;
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await click(namedButton('Load fixture'));
    await click(namedButton('Preflight 体检'));
    await click(namedButton('运行出版前体检'));
    expect(status()).toBe('体检通过');
    expect(host.textContent).toContain('exact preflight detail');

    await click(host.querySelector<HTMLButtonElement>('.abf-tree-text')!);
    const editor = host.querySelector<HTMLTextAreaElement>('.abf-tree-edit')!;
    editor.value = '修改后的正文';
    await act(async () => { editor.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })); });
    expect(host.querySelector('#draft')?.textContent).toBe('edited');
    expect(status()).toContain('请重新运行出版前体检');

    await click(namedButton('还原原文'));
    await click(namedButton('确认还原'));
    expect(host.querySelector('#draft')?.textContent).toBe('original');
    expect(status()).toContain('请重新运行出版前体检');
    expect(host.textContent).not.toContain('exact preflight detail');
    expect(preflight).toHaveBeenCalledTimes(1);

    await click(namedButton('运行出版前体检'));
    expect(preflight).toHaveBeenCalledTimes(2);
    expect(status()).toBe('体检通过');
  } finally {
    await act(() => root.unmount());
    host.remove();
    environment.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

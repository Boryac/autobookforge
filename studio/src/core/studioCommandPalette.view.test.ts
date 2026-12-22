// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioCommandPalette, type StudioCommand } from '../components/StudioCommandPalette';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

it('uses keyboard focus and opens the existing safe previews and preflight without executing or editing', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const book: BookAst = { title: 'Synthetic', source_kind: 'txt', total_blocks: 4, word_count: 0,
    chapters: ['one', 'two'].map(id => ({ id, title: id, word_count: 0, blocks: [
      { kind: 'paragraph', text: id }, { kind: 'paragraph', text: 'rest' },
    ] })) };
  const current: { ast: BookAst | null } = { ast: null };
  const preflight = vi.spyOn(api, 'preflight');
  const build = vi.spyOn(api, 'buildFromAst');
  function Harness() {
    const studio = useStudio(); current.ast = studio.ast;
    return h('div', null, h('textarea', { id: 'typing' }),
      h('button', { id: 'load-palette', onClick: () => studio.loadAst(book) }), h(StudioMode));
  }
  const byText = (text: string) => [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === text)!;
  const input = () => host.querySelector<HTMLInputElement>('[aria-label="Studio 命令面板"] input')!;
  function key(target: EventTarget, value: string, ctrlKey = false) {
    target.dispatchEvent(new KeyboardEvent('keydown', { key: value, ctrlKey, bubbles: true, cancelable: true }));
  }
  function filter(value: string) {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input(), value);
    input().dispatchEvent(new Event('input', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#load-palette')!.click());
    const original = current.ast;
    const typing = host.querySelector<HTMLTextAreaElement>('#typing')!;
    await act(() => { typing.focus(); key(typing, 'k', true); });
    expect(input()).toBeNull();
    await act(() => { typing.blur(); key(document.body, 'k', true); });
    expect(document.activeElement).toBe(input());
    const active = () => document.getElementById(input().getAttribute('aria-activedescendant')!)!;
    expect(active().textContent).toBe('打开出版前体检');
    await act(() => key(input(), 'ArrowDown'));
    expect(active().textContent).toBe('在当前章后插入章节');
    await act(() => key(input(), 'Enter'));
    expect(input()).toBeNull();
    expect(document.activeElement?.getAttribute('aria-label')).toBe('章节结构编辑');
    expect(host.querySelector('[aria-label="插入空白章节"]')).not.toBeNull();
    expect(current.ast).toBe(original);
    await act(() => byText('取消插入章节').click());

    await act(() => byText('命令面板').click());
    await act(() => filter('split'));
    expect(active().textContent).toBe('打开拆章表单');
    await act(() => key(input(), 'Enter'));
    expect(host.querySelector('[aria-label="拆分当前章"]')).not.toBeNull();
    expect(current.ast).toBe(original);
    await act(() => byText('取消拆分').click());

    await act(() => byText('命令面板').click());
    await act(() => filter('merge'));
    await act(() => key(input(), 'Enter'));
    expect(host.querySelector('[aria-label="合章预览"]')).not.toBeNull();
    expect(byText('确认合并相邻章节').disabled).toBe(true);
    expect(current.ast).toBe(original);
    await act(() => byText('取消合章').click());

    const trigger = byText('命令面板');
    await act(() => trigger.click());
    await act(() => filter('not available'));
    expect(input().hasAttribute('aria-activedescendant')).toBe(false);
    await act(() => key(input(), 'Escape'));
    expect(document.activeElement).toBe(trigger);
    await act(() => trigger.click());
    await act(() => filter('preflight'));
    await act(() => key(input(), 'Enter'));
    expect(document.activeElement?.getAttribute('aria-selected')).toBe('true');
    expect(document.activeElement?.textContent).toContain('Preflight');
    expect(preflight).not.toHaveBeenCalled();
    expect(build).not.toHaveBeenCalled();
    expect(current.ast).toBe(original);
  } finally {
    await act(() => root.unmount()); host.remove(); preflight.mockRestore(); build.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

it('keeps the same live action on reorder and requires explicit selection after removal or same-ID replacement', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const old = vi.fn(), safe = vi.fn(), other = vi.fn(), changed = vi.fn();
  const one: StudioCommand = { id: 'first', label: 'First command', keywords: 'alpha', run: old };
  const two: StudioCommand = { id: 'second', label: 'Second command', keywords: 'beta', run: safe };
  const three: StudioCommand = { id: 'third', label: 'Third command', keywords: 'gamma', run: other };
  const replacement: StudioCommand = { ...one, run: changed };
  const render = (commands: StudioCommand[]) => act(() => root.render(h(StudioCommandPalette, { commands })));
  const button = () => host.querySelector<HTMLButtonElement>('button')!;
  const input = () => host.querySelector<HTMLInputElement>('input[role="combobox"]')!;
  const chosen = () => {
    const id = input().getAttribute('aria-activedescendant');
    return id ? document.getElementById(id)?.textContent : null;
  };
  const key = (keyValue: string) => act(() => {
    input().dispatchEvent(new KeyboardEvent('keydown', { key: keyValue, bubbles: true, cancelable: true }));
  });
  try {
    await render([one, two, three]);
    await act(() => button().click());
    await key('ArrowDown');
    expect(chosen()).toBe('Second command');
    await render([two, one, three]);
    expect(chosen()).toBe('Second command');
    await key('Enter');
    expect(safe).toHaveBeenCalledTimes(1);
    expect(old).not.toHaveBeenCalled();
    expect(input()).toBeNull();

    await render([one, two]);
    await act(() => button().click());
    expect(chosen()).toBe('First command');
    await render([replacement, two]);
    expect(chosen()).toBeNull();
    await key('Enter');
    expect(changed).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(input());
    await key('ArrowDown');
    expect(chosen()).toBe('First command');
    await key('Enter');
    expect(changed).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(button());

    await act(() => button().click());
    await key('ArrowDown');
    expect(chosen()).toBe('Second command');
    await render([three, replacement]);
    expect(chosen()).toBeNull();
    await key('Enter');
    expect(changed).toHaveBeenCalledTimes(1);
    expect(other).not.toHaveBeenCalled();
    await key('ArrowUp');
    expect(chosen()).toBe('First command');
    await key('Escape');
    expect(document.activeElement).toBe(button());
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

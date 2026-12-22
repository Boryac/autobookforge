// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioNativeProjectStarter } from '../components/StudioNativeProjectStarter';
import { prepareNativeProjectStarter } from './studioNativeProjectStarter';

const base = { directory: "D:\\书稿目录\\Author's book", source: 'chapters/卷一.md', title: "作者的书; & 'Literary'", category: 'classics' };
it('builds exact default dry-run with safely quoted manual argv and native preset mapping', () => {
  const plan = prepareNativeProjectStarter(base)!;
  expect(plan).toEqual({
    command: "& abf-project-init 'D:/书稿目录/Author''s book' 'classics' '作者的书; & ''Literary''' 'chapters/卷一.md'",
    destination: "D:/书稿目录/Author's book/Bookfile.toml", preset: 'classic', title: base.title, source: base.source,
  });
  expect(prepareNativeProjectStarter({ ...base, category: 'novel' })?.preset).toBe('literary');
  expect(prepareNativeProjectStarter({ ...base, category: 'reference' })?.preset).toBe('business');
  expect(prepareNativeProjectStarter({ ...base, directory: 'D:\\' })?.destination).toBe('D:/Bookfile.toml');
  expect(plan.command).not.toContain('--write');
});
it('rejects unsupported and escape-prone path/title/category input without guessing an alternative', () => {
  for (const input of [
    { directory: '' }, { directory: '.\\Local' }, { directory: '\\\\server\\books' }, { directory: '\\\\?\\D:\\books' },
    { directory: 'D:\\book\\..\\home' }, { directory: 'D:\\Con\\book' }, { directory: 'D:\\Café\\\\book' },
    { source: '../private.txt' }, { source: 'D:/absolute.md' }, { source: 'a\\separators.md' }, { source: './bad.md' },
    { source: 'part/COn.txt' }, { source: 'part/.md' }, { source: 'payload.epub' }, { title: 'a'.repeat(321) },
    { title: '书'.repeat(107) }, { title: 'multi\nline' }, { title: '“quoted”' }, { title: '"quoted"' }, { category: 'other' },
  ]) expect(prepareNativeProjectStarter({ ...base, ...input })).toBeNull();
});
it('requires recording a preview before explicit manual write, revoking command on either scope or consent change', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name=' + name + ']')!;
  const button = (label: string) => [...host.querySelectorAll('button')].find(item => item.textContent === label)!;
  async function enter(key: string, value: string) {
    const node = get<HTMLInputElement>('bookfile-' + key), setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!;
    await act(() => { setter.call(node, value); node.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  try {
    await act(() => root.render(h(StudioNativeProjectStarter)));
    await act(() => button('从现有稿件准备 Bookfile').click());
    expect(get('bookfile-preview-command')).toBeNull();
    await enter('directory',base.directory); await enter('source',base.source); await enter('title',base.title);
    await act(() => {
      const select = get<HTMLSelectElement>('bookfile-category');
      select.value = base.category; select.dispatchEvent(new Event('change', { bubbles: true }));
    });
    await act(() => button('准备只读预览命令').click());
    expect(get<HTMLTextAreaElement>('bookfile-preview-command').value).toBe(prepareNativeProjectStarter(base)!.command);
    expect(get('bookfile-write-command')).toBeNull();
    await act(() => get<HTMLInputElement>('bookfile-write-consent').click());
    expect(get<HTMLTextAreaElement>('bookfile-write-command').value).toBe(prepareNativeProjectStarter(base)!.command + ' --write');
    await act(() => get<HTMLInputElement>('bookfile-write-consent').click());
    expect(get('bookfile-write-command')).toBeNull();
    await act(() => get<HTMLInputElement>('bookfile-write-consent').click());
    await enter('source','other.md');
    expect(get('bookfile-preview-command')).toBeNull();
    expect(get('bookfile-write-command')).toBeNull();
    await act(() => button('准备只读预览命令').click());
    expect(get<HTMLTextAreaElement>('bookfile-preview-command').value).toContain("'other.md'");
    expect(get<HTMLInputElement>('bookfile-write-consent').checked).toBe(false);
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals();
  }
});

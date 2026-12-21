// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioProvider, useStudio } from '../state/store';
import { SettingsCanvas } from '../components/views/Settings';
import type { BookAst } from '../types';

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const manuscript: BookAst = {
  title: 'Original title', source_kind: 'txt', total_blocks: 1, word_count: 5,
  rights: 'Original rights', chapters: [{ id: 'one', title: 'Chapter 1', blocks: [{ kind: 'paragraph', text: 'Never edit the source body.' }], word_count: 5 }],
};
function Harness() {
  const { original, ast, loadAst } = useStudio();
  useEffect(() => { loadAst(manuscript); }, [loadAst]);
  return <><SettingsCanvas /><output id="current">{ast?.rights}</output><output id="original">{original?.rights}</output></>;
}

it('updates copyright and TOML previews before apply, validates ISBN, and discards without altering the source', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (text: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim() === text)!;
  const input = (selector: string, value: string) => {
    const node = element.querySelector<HTMLInputElement | HTMLTextAreaElement>(selector)!;
    const prototype = node instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  };
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => input('#set-rights', 'New rights'));
    expect(element.querySelector('[aria-label="版权页预览"]')?.textContent).toContain('New rights');
    expect(element.querySelector('#toml-preview')?.textContent).toContain('New rights');
    expect(element.querySelector('#current')?.textContent).toBe('Original rights');
    await act(() => input('#set-isbn', 'invalid'));
    expect(button('应用到草稿').disabled).toBe(true);
    expect(element.querySelector('#set-isbn')?.getAttribute('aria-invalid')).toBe('true');
    await act(() => button('取消修改').click());
    expect(element.querySelector('[aria-label="版权页预览"]')?.textContent).not.toContain('New rights');
    await act(() => input('#set-rights', 'Applied rights'));
    await act(() => button('应用到草稿').click());
    expect(element.querySelector('#current')?.textContent).toBe('Applied rights');
    expect(element.querySelector('#original')?.textContent).toBe('Original rights');
    expect(manuscript.chapters[0].blocks[0].text).toBe('Never edit the source body.');
  } finally {
    await act(() => root.unmount());
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { api } from '../ipc';
import { NativeChapterPreview } from '../components/NativeChapterPreview';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('uses only the selected native chapter and discards a stale HTML response', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const native = '__TAURI_INTERNALS__';
  const doc = '<!DOCTYPE html><html lang="zh-CN"><head><title>proof</title></head><body>proof</body></html>';
  let resolve!: (html: string) => void;
  const render = vi.spyOn(api, 'renderPreviewHtml')
    .mockReturnValueOnce(new Promise<string>(done => { resolve = done; }))
    .mockResolvedValue(doc);
  const book: BookAst = { title: 'fixture', source_kind: 'txt', total_blocks: 2, word_count: 2,
    chapters: ['one', 'two'].map(id => ({ id, title: id, word_count: 1,
      blocks: [{ kind: 'paragraph', text: id }] })) };
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness() {
    const { ast, loadAst, setOptions } = useStudio();
    return h('div', null, h('button', { id: 'load', onClick: () => loadAst(book) }),
      h('button', { id: 'vertical', onClick: () => setOptions({ vertical: true }) }),
      h(NativeChapterPreview, { chapter: ast?.chapters[1] }));
  }
  const click = (selector: string) => host.querySelector<HTMLButtonElement>(selector)!.click();
  try {
    Object.defineProperty(window, native, { value: {}, configurable: true });
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => click('#load'));
    const preview = 'section button';
    await act(() => click(preview));
    expect(render.mock.calls[0][0].chapters.map(ch => ch.id)).toEqual(['two']);
    await act(() => click('#vertical'));
    await act(async () => resolve(doc));
    expect(host.querySelector('iframe')).toBeNull();
    await act(async () => click(preview));
    expect(render.mock.calls[1][1].vertical).toBe(true);
    const iframe = host.querySelector('iframe')!;
    expect(iframe.getAttribute('sandbox')).toBe('');
    expect(iframe.getAttribute('srcdoc')).toContain("default-src 'none'");
    expect(iframe.getAttribute('srcdoc')).toContain('<title>proof</title>');
  } finally {
    await act(() => root.unmount());
    Reflect.deleteProperty(window, native);
    render.mockRestore();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

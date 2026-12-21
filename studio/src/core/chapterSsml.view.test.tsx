// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ChapterSsmlPreview } from '../components/views/ChapterSsmlPreview';
import { api } from '../ipc';
import type { BookAst } from '../types';

vi.mock('../ipc', async original => ({ ...await original<typeof import('../ipc')>(), isTauri: () => true }));

it('requests and copies only explicitly generated SSML for the current exact selected draft chapter', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const ast: BookAst = {
    title: 'Private manuscript attribute', author: 'Private author', language: 'zh-CN',
    total_blocks: 2, word_count: 8, source_kind: 'md',
    chapters: [
      { id: 'private-first', title: 'First peer', word_count: 4, blocks: [{ kind: 'verse', text: 'Peer text' }] },
      { id: 'selected', title: '埋雨', word_count: 4, blocks: [{ kind: 'paragraph', text: '段落 & 内容', translation: 'omit' }] },
    ],
  };
  const documentXml = '<?xml version="1.0"?><speak>段落 &amp; 内容</speak>';
  let settle!: (value: Awaited<ReturnType<typeof api.previewChapterSsml>>) => void;
  const generate = vi.spyOn(api, 'previewChapterSsml').mockImplementationOnce(() => new Promise(resolve => { settle = resolve; }))
    .mockResolvedValue({ chapter_id: 'selected', document: documentXml });
  const clipboard = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText } });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const render = (index: number, book = ast) => act(() => root.render(<ChapterSsmlPreview ast={book} chapterIndex={index} lang="en" />));
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label);
  const click = (label: string) => act(async () => { button(label)!.click(); });
  try {
    await render(1);
    expect(generate).not.toHaveBeenCalled();
    await click('Chapter SSML script');
    expect(generate).not.toHaveBeenCalled();
    await click('Generate SSML preview');
    expect(generate.mock.calls[0]).toEqual([
      { id: 'selected', title: '埋雨', blocks: [{ kind: 'paragraph', level: undefined, text: '段落 & 内容' }] },
      'zh-CN',
    ]);
    await render(0);
    await act(async () => settle({ chapter_id: 'selected', document: 'stale XML' }));
    expect(host.textContent).not.toContain('stale XML');
    expect(button('Copy SSML')).toBeUndefined();
    await render(1);
    await click('Chapter SSML script');
    await click('Generate SSML preview');
    expect(host.querySelector('pre')?.textContent).toBe(documentXml);
    expect(host.querySelector('speak')).toBeNull();
    expect(writeText).not.toHaveBeenCalled();
    await click('Copy SSML');
    expect(writeText.mock.calls).toEqual([[documentXml]]);
    await click('Chapter SSML script');
    expect(button('Copy SSML')).toBeUndefined();

    const over = { ...ast, chapters: [ast.chapters[0], { ...ast.chapters[1],
      blocks: [{ kind: 'paragraph' as const, text: '文'.repeat(50_000) }],
    }] };
    await render(1, over);
    await click('Chapter SSML script');
    await click('Generate SSML preview');
    expect(host.textContent).toContain('Nothing was sent or truncated');
    expect(generate).toHaveBeenCalledTimes(2);
  } finally {
    await act(() => root.unmount());
    if (clipboard) Object.defineProperty(navigator, 'clipboard', clipboard);
    else Reflect.deleteProperty(navigator, 'clipboard');
    host.remove();
    generate.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

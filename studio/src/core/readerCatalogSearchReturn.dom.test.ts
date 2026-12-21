// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

function catalog() {
  return JSON.stringify({
    version: 1,
    authors: [{ id: 'author', name: '测试作者' }],
    works: [['needle', '纸针'], ['lamp', '石灯']].map(([id, title]) => ({
      id, title, author: 'author',
      editions: [{
        id: 'edition', label: '测试版', format: 'web',
        chapters: [{ id: 'chapter', title: '首章', paragraphs: ['测试正文。'] }],
      }],
    })),
  });
}

it('restores a catalog search after opening a work, but resets it when loading another catalog', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#catalog');
  const payload = new TextEncoder().encode(catalog());
  vi.stubGlobal('fetch', vi.fn(async () => ({
    ok: true,
    body: new ReadableStream<Uint8Array>({
      start(controller) { controller.enqueue(payload); controller.close(); },
    }),
  })));
  const nav = (hash: string) => {
    history.replaceState(null, '', hash);
    window.dispatchEvent(new Event('hashchange'));
  };
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const search = () => document.querySelector<HTMLInputElement>('#catalog-search')!;
    const titles = () => [...document.querySelectorAll('.work-title')].map(link => link.textContent);
    await vi.waitFor(() => expect(titles()).toEqual(['纸针', '石灯']));

    search().value = '针';
    search().dispatchEvent(new Event('input'));
    expect(titles()).toEqual(['纸针']);
    search().focus();
    search().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    expect(document.activeElement?.textContent).toBe('纸针');

    nav(document.activeElement!.getAttribute('href')!);
    expect(document.querySelector('#view h1')?.textContent).toBe('纸针');
    nav('#catalog');
    expect.soft(search().value).toBe('针');
    expect.soft(titles()).toEqual(['纸针']);

    const localInput = document.querySelector<HTMLInputElement>('#import')!;
    Object.defineProperty(localInput, 'files', {
      configurable: true,
      value: [new File([catalog()], 'catalog.json', { type: 'application/json' })],
    });
    localInput.dispatchEvent(new Event('change'));
    await vi.waitFor(() => expect(document.querySelector('#status')?.textContent).toBe('已打开本地书库。'));
    expect(search().value).toBe('');
    expect(titles()).toEqual(['纸针', '石灯']);
  } finally {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

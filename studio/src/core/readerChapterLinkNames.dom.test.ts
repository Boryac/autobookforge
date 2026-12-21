// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('names the next and previous chapter destinations and restores focus at route boundaries', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#read/book/edition/first');
  const bytes = new TextEncoder().encode(JSON.stringify({
    version: 1,
    authors: [{ id: 'author', name: '作者' }],
    works: [{ id: 'book', title: '测试书', author: 'author', editions: [{
      id: 'edition', label: '测试版', format: 'web',
      chapters: [['first', '旧港'], ['middle', '海桥'], ['last', '旧港']].map(([id, title]) => ({
        id, title, paragraphs: ['正文。'],
      })),
    }] }],
  }));
  vi.stubGlobal('fetch', vi.fn(async () => ({
    ok: true,
    body: new ReadableStream<Uint8Array>({
      start(controller) { controller.enqueue(bytes); controller.close(); },
    }),
  })));
  const links = () => Array.from(document.querySelectorAll('nav[aria-label="章节切换"] a'));
  const open = (link: Element) => {
    history.replaceState(null, '', link.getAttribute('href')!);
    window.dispatchEvent(new Event('hashchange'));
    expect(document.activeElement?.id).toBe('chapter-heading');
  };
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(() => expect(links().map(link => link.textContent)).toEqual(['下一章']));
    expect.soft(links()[0].getAttribute('aria-label')).toBe('下一章：第 2 章 海桥');
    expect(links()[0].getAttribute('href')).toBe('#read/book/edition/middle');

    open(links()[0]);
    expect(document.querySelector('#chapter-heading')?.textContent).toBe('海桥');
    expect(links().map(link => link.textContent)).toEqual(['上一章', '下一章']);
    expect.soft(links().map(link => link.getAttribute('aria-label')))
      .toEqual(['上一章：第 1 章 旧港', '下一章：第 3 章 旧港']);
    expect(links().map(link => link.getAttribute('href')))
      .toEqual(['#read/book/edition/first', '#read/book/edition/last']);

    open(links()[1]);
    expect(document.querySelector('#chapter-heading')?.textContent).toBe('旧港');
    expect(links().map(link => link.textContent)).toEqual(['上一章']);
    expect.soft(links()[0].getAttribute('aria-label')).toBe('上一章：第 2 章 海桥');
    expect(links()[0].getAttribute('href')).toBe('#read/book/edition/middle');
  } finally {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('bounds both catalog directories independently and still searches all metadata', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#catalog');
  const items = Array.from({ length: 50 }, (_, i) => i + 1);
  const bytes = new TextEncoder().encode(JSON.stringify({
    version: 1,
    authors: items.map(i => ({ id: 'author-' + i, name: '作者 ' + i })),
    series: items.map(i => ({ id: 'series-' + i, title: '书系 ' + i })),
    works: [[1, '首部作品'], [50, '末项作品']].map(([i, title]) => ({
      id: 'work-' + i, title, author: 'author-' + i, series: 'series-' + i,
      editions: [{
        id: 'edition', label: '测试版', format: 'web',
        chapters: [{ id: 'chapter', title: '首章', paragraphs: ['测试正文。'] }],
      }],
    })),
  }));
  vi.stubGlobal('fetch', vi.fn(async () => ({
    ok: true,
    body: new ReadableStream<Uint8Array>({
      start(controller) { controller.enqueue(bytes); controller.close(); },
    }),
  })));
  const pane = (name: string) => document.querySelector<HTMLElement>('nav[aria-label="'+name+'"]')!;
  const anchors = (name: string) => [...pane(name).querySelectorAll<HTMLAnchorElement>('a')];
  const controls = (name: string) => [...pane(name+'分页').querySelectorAll<HTMLButtonElement>('button')];
  const status = (name: string) => pane(name+'分页').querySelector('[role="status"]')!.textContent;
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(() => expect(document.querySelector('nav[aria-label="作者"]')).not.toBeNull());
    expect(anchors('作者')).toHaveLength(24);
    expect(anchors('书系')).toHaveLength(24);
    expect(controls('作者')[0].disabled).toBe(true);
    expect(controls('书系')[0].disabled).toBe(true);
    expect(status('作者')).toContain('1–24 / 50');
    expect(status('书系')).toContain('1–24 / 50');

    const [authorPrevious, authorNext] = controls('作者');
    authorNext.focus();
    authorNext.click();
    expect(anchors('作者')).toHaveLength(24);
    expect(anchors('作者')[0].getAttribute('href')).toBe('#author/author-25');
    expect(status('作者')).toContain('25–48 / 50');
    expect(document.activeElement).toBe(authorNext);
    authorNext.click();
    expect(anchors('作者').map(a => a.getAttribute('href'))).toEqual(['#author/author-49', '#author/author-50']);
    expect(status('作者')).toContain('49–50 / 50');
    expect(authorNext.disabled).toBe(true);
    expect(document.activeElement).toBe(authorPrevious);
    expect(anchors('书系')[0].getAttribute('href')).toBe('#series/series-1');

    const search = document.querySelector<HTMLInputElement>('#catalog-search')!;
    search.value = '书系 50';
    search.dispatchEvent(new Event('input'));
    expect([...document.querySelectorAll('a.work-title')].map(a => a.textContent)).toEqual(['末项作品']);
    search.value = '作者 50';
    search.dispatchEvent(new Event('input'));
    expect([...document.querySelectorAll('a.work-title')].map(a => a.textContent)).toEqual(['末项作品']);

    const seriesNext = controls('书系')[1];
    seriesNext.click();
    expect(anchors('书系')).toHaveLength(24);
    expect(anchors('书系')[0].getAttribute('href')).toBe('#series/series-25');
    seriesNext.click();
    expect(anchors('书系').map(a => a.getAttribute('href'))).toEqual(['#series/series-49', '#series/series-50']);
    const target = anchors('书系')[1];
    history.replaceState(null, '', target.getAttribute('href')!);
    window.dispatchEvent(new Event('hashchange'));
    expect(document.querySelector('#view h1')?.textContent).toBe('书系 50');
    expect(document.activeElement?.textContent).toBe('书系 50');
    expect([...document.querySelectorAll('a.work-title')].map(a => a.textContent)).toEqual(['末项作品']);
  } finally {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

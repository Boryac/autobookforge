// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('bounds catalog cards to 24 while retaining all works in filtering and paging', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#catalog');
  const bytes = new TextEncoder().encode(JSON.stringify({
    version: 1,
    authors: [{ id: 'author', name: '测试作者' }],
    works: Array.from({ length: 50 }, (_, i) => ({
      id: 'work-' + (i + 1), title: '作品 ' + (i + 1), author: 'author',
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
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const links = () => [...document.querySelectorAll<HTMLAnchorElement>('a.work-title')];
    const navigation = () => document.querySelector<HTMLElement>('[aria-label="作品分页"]')!;
    const previous = () => navigation().querySelectorAll<HTMLButtonElement>('button')[0];
    const next = () => navigation().querySelectorAll<HTMLButtonElement>('button')[1];
    const status = () => document.querySelector('#catalog-search')!.parentElement!.querySelector('[role="status"]')!.textContent;
    await vi.waitFor(() => expect(links().length).toBeGreaterThan(0));
    expect(links()[0].textContent).toBe('作品 1');
    expect(links()).toHaveLength(24);
    expect(status()).toContain('1–24 / 50');
    expect(previous().disabled).toBe(true);
    expect(next().disabled).toBe(false);
    next().focus();
    next().click();
    expect(links()).toHaveLength(24);
    expect(links()[0].textContent).toBe('作品 25');
    expect(status()).toContain('25–48 / 50');
    expect(document.activeElement).toBe(next());
    next().click();
    expect(links().map(link => link.textContent)).toEqual(['作品 49', '作品 50']);
    expect(links()[1].getAttribute('href')).toBe('#work/work-50');
    expect(status()).toContain('49–50 / 50');
    expect(next().disabled).toBe(true);
    expect(document.activeElement).toBe(previous());
    previous().click();
    expect(links()[0].textContent).toBe('作品 25');

    const search = document.querySelector<HTMLInputElement>('#catalog-search')!;
    search.focus();
    search.value = '作品 50';
    search.dispatchEvent(new Event('input'));
    expect(document.activeElement).toBe(search);
    expect(links().map(link => link.textContent)).toEqual(['作品 50']);
    expect(navigation().hidden).toBe(true);
    search.value = '';
    search.dispatchEvent(new Event('input'));
    expect(links()).toHaveLength(24);
    expect(links()[0].textContent).toBe('作品 1');
  } finally {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

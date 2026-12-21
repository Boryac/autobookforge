// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('counts the current chapter once when rapid contents clicks supersede a queued navigation', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#read/book/old/intro');
  const edition = (id: string) => ({
    id, label: id, format: 'web', chapters: ['intro', 'two', 'three'].map(chapter => ({
      id: chapter, title: chapter, paragraphs: ['Text ' + chapter],
    })),
  });
  const raw = JSON.stringify({
    version: 1, authors: [{ id: 'author', name: 'Author' }],
    works: [{ id: 'book', title: 'Book', author: 'author',
      editions: [edition('old'), { ...edition('new'), supersedes: 'old' }] }],
  });
  vi.stubGlobal('fetch', vi.fn(async () => new Response(raw)));
  const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', { configurable: true, value: vi.fn() });
  const rows = () => Array.from(document.querySelectorAll<HTMLTableRowElement>('#stats-preview tbody tr'),
    row => Array.from(row.cells, cell => cell.textContent));
  const click = (selector: string) => document.querySelector<HTMLElement>(selector)!.click();
  const nextHash = () => new Promise<void>(resolve => window.addEventListener('hashchange', () => resolve(), { once: true }));
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(() => expect(document.querySelector('.prose p')?.textContent).toBe('Text intro'));
    document.querySelector<HTMLDetailsElement>('#reading-stats')!.open = true;
    click('#stats-toggle');
    click('#reader-locate-contents');
    click('#reader-return-text');
    expect(rows()).toEqual([]);

    const switchEvent = nextHash();
    click('a[href="#read/book/new/intro"]');
    await switchEvent;
    expect(rows()).toEqual([['book / new / intro', '1', '0', '0']]);

    const twoNavigations = () => new Promise<void>(resolve => {
      let count = 0;
      function seen() {
        if (++count !== 2) return;
        window.removeEventListener('hashchange', seen);
        resolve();
      }
      window.addEventListener('hashchange', seen);
    });
    const rapidEvents = twoNavigations();
    click('a[href="#read/book/new/two"]');
    click('a[href="#read/book/new/three"]');
    await rapidEvents;
    expect.soft(document.querySelector('.prose p')?.textContent).toBe('Text three');
    expect.soft(rows()).toEqual([
      ['book / new / intro', '1', '0', '0'], ['book / new / three', '1', '0', '0'],
    ]);

    const visibleSame = twoNavigations();
    window.location.hash = '#read/book/new/two';
    window.location.hash = '#read/book/new/three';
    await visibleSame;
    expect.soft(rows().find(row => row[0] === 'book / new / three')?.[1]).toBe('1');

    const backEvent = nextHash();
    history.back();
    await backEvent;
    expect(document.querySelector('.prose p')?.textContent).toBe('Text two');
    const programmaticEvent = nextHash();
    window.location.hash = '#read/book/old/intro';
    await programmaticEvent;
    expect(document.querySelector('.prose p')?.textContent).toBe('Text intro');
    expect(rows().find(row => row[0] === 'book / old / intro')).toEqual(['book / old / intro', '1', '0', '0']);
  } finally {
    if (scroll) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', scroll);
    else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView');
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

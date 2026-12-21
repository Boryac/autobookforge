// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('brings the new page start into view after a keyboard turn from the prose', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#read/book/edition/chapter');
  vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify({
    version: 1,
    authors: [{ id: 'author', name: 'Author' }],
    works: [{ id: 'book', title: 'Book', author: 'author', editions: [{
      id: 'edition', label: 'Edition', format: 'web',
      chapters: [{ id: 'chapter', title: 'Chapter', paragraphs: ['x'.repeat(397) + 'Find me.', 'Second page.'] }],
    }] }],
  }))));
  const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView');
  const intoView = vi.fn();
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', { configurable: true, value: intoView });
  const press = (element: Element) => element.dispatchEvent(new KeyboardEvent('keydown', {
    key: 'PageDown', bubbles: true, cancelable: true,
  }));
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(() => expect(document.querySelector('.prose')?.textContent).toContain('Second page.'));
    const mode = document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value = 'compact';
    mode.dispatchEvent(new Event('change'));
    const prose = document.querySelector<HTMLElement>('.prose')!;
    expect(prose.textContent).not.toContain('Second page.');

    const search = document.querySelector<HTMLInputElement>('#edition-search')!;
    search.closest('details')!.open = true;
    search.value = 'Find me.';
    search.form!.dispatchEvent(new Event('submit', { cancelable: true }));
    search.closest('details')!.querySelector<HTMLButtonElement>('ol button')!.click();
    expect(document.activeElement).toBe(prose.querySelector('p'));
    intoView.mockClear();

    press(document.activeElement!);
    expect(prose.textContent).toBe('Second page.');
    expect(document.activeElement).toBe(prose);
    expect(intoView.mock.contexts).toEqual([prose]);
    expect(intoView).toHaveBeenCalledWith({ block: 'start' });

    intoView.mockClear();
    press(prose); // Nothing changed at the last-page boundary.
    expect(intoView).not.toHaveBeenCalled();
    const previous = document.querySelector<HTMLButtonElement>('.pager button')!;
    previous.focus();
    previous.click();
    expect(prose.textContent).toContain('Find me.');
    expect(document.activeElement).toBe(previous);
    expect(intoView).not.toHaveBeenCalled();
  } finally {
    if (scroll) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', scroll);
    else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView');
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

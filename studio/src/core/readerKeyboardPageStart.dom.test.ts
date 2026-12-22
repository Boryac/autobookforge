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
    const announcement = document.querySelector<HTMLElement>('.pager [role="status"]')!;
    const output = document.querySelector<HTMLOutputElement>('.pager output')!;
    expect(announcement.textContent).toBe('');
    expect(output.getAttribute('aria-live')).toBe('off');
    const observer = new MutationObserver(()=>{});
    observer.observe(announcement,{subtree:true,childList:true,characterData:true});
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
    expect(announcement.textContent).toBe('');
    expect(observer.takeRecords()).toHaveLength(0);
    intoView.mockClear();

    press(document.activeElement!);
    expect(prose.textContent).toBe('Second page.');
    expect(document.activeElement).toBe(prose);
    expect(intoView.mock.contexts).toEqual([prose]);
    expect(intoView).toHaveBeenCalledWith({ block: 'start' });
    expect(announcement.textContent).toBe(output.value+' \u5df2\u5230\u5f53\u524d\u7248\u672b\u5c3e\u3002');
    expect(announcement.textContent).toContain('2 / 2');
    expect(observer.takeRecords()).toHaveLength(1);

    intoView.mockClear();
    press(prose); // Nothing changed at the last-page boundary.
    expect(observer.takeRecords()).toHaveLength(0);
    expect(intoView).not.toHaveBeenCalled();
    const previous = document.querySelector<HTMLButtonElement>('.pager button')!;
    previous.focus();
    previous.click();
    expect(prose.textContent).toContain('Find me.');
    expect(document.activeElement).toBe(previous);
    expect(announcement.textContent).toBe(output.value);
    expect(announcement.textContent).toContain('1 / 2');
    expect(observer.takeRecords()).toHaveLength(1);
    const line = document.querySelector<HTMLInputElement>('#line')!;
    line.value = '1.9';
    line.dispatchEvent(new Event('input'));
    expect(observer.takeRecords()).toHaveLength(0);
    expect(announcement.textContent).toContain('1 / 2');
    observer.disconnect();
    expect(intoView).not.toHaveBeenCalled();
  } finally {
    if (scroll) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', scroll);
    else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView');
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

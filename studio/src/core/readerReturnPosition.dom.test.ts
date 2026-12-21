// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('returns from the contents to the last explicit paragraph in continuous reading', async () => {
  const parsed = new DOMParser().parseFromString(readerHtml, 'text/html');
  document.body.innerHTML = parsed.body.innerHTML;
  history.replaceState(null, '', '#read/book/edition/chapter');
  const payload = new TextEncoder().encode(JSON.stringify({
    version: 1,
    authors: [{ id: 'author', name: '测试作者' }],
    works: [{
      id: 'book', author: 'author', title: '测试书',
      editions: [{
        id: 'edition', label: '测试版', format: 'web',
        chapters: [{ id: 'chapter', title: '首章', paragraphs: ['第一段。', '第二段。', '第三段。'] }],
      }],
    }],
  }));
  vi.stubGlobal('fetch', vi.fn(async () => ({
    ok: true,
    body: new ReadableStream<Uint8Array>({
      start(controller) { controller.enqueue(payload); controller.close(); },
    }),
  })));
  const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
    configurable: true, value: vi.fn(),
  });
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(() => expect(document.querySelector('.prose [data-paragraph="3"]')).not.toBeNull());
    const contents = document.querySelector<HTMLDetailsElement>('#reader-return-text')!.closest('details')!;
    const returnButton = contents.querySelector<HTMLButtonElement>('button')!;
    contents.open = true;
    returnButton.click();
    expect(document.activeElement?.getAttribute('data-paragraph')).toBe('1');

    const notesToggle = Array.from(document.querySelectorAll('details')).find(item => item.querySelector('summary')?.textContent === '私人批注')!;
    const notes = notesToggle.querySelector<HTMLElement>('.notes')!;
    notes.closest('details')!.open = true;
    notes.querySelector<HTMLButtonElement>('button')!.click();
    notes.querySelector<HTMLInputElement>('#note-paragraph')!.value = '3';
    notes.querySelector<HTMLTextAreaElement>('#note-text')!.value = '明确定位第三段。';
    notes.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    notes.querySelector<HTMLButtonElement>('button[data-note-position="3"]')!.click();
    expect(document.activeElement?.getAttribute('data-paragraph')).toBe('3');

    returnButton.focus();
    returnButton.click();
    expect(document.activeElement?.getAttribute('data-paragraph')).toBe('3');
  } finally {
    if (scroll) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', scroll);
    else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView');
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

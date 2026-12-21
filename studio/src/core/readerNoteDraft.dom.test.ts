// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('keeps an unsaved private note edit while another note is added or removed', async () => {
  const catalog = {
    version: 1,
    authors: [{ id: 'author', name: 'Author' }],
    works: [{ id: 'book', author: 'author', title: 'Book', editions: [{
      id: 'edition', label: 'Edition', format: 'web',
      chapters: [{ id: 'chapter', title: 'Chapter', paragraphs: ['Text.'] }],
    }] }],
  };
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#read/book/edition/chapter');
  const bytes = new TextEncoder().encode(JSON.stringify(catalog));
  vi.stubGlobal('fetch', vi.fn(async () => ({
    ok: true,
    body: new ReadableStream<Uint8Array>({
      start(controller) { controller.enqueue(bytes); controller.close(); },
    }),
  })));
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const activate = () => [...document.querySelectorAll<HTMLButtonElement>('details .notes button')]
      .find(button => button.textContent === '开启本次批注');
    await vi.waitFor(() => expect(activate()).toBeDefined());
    activate()!.closest('details')!.open = true;
    activate()!.click();
    const note = document.querySelector<HTMLTextAreaElement>('#note-text')!;
    const add = (text: string) => { note.value = text; note.form!.requestSubmit(); };
    const edits = () => [...document.querySelectorAll<HTMLButtonElement>('[data-note-edit]')];
    add('First note');
    edits()[0].click();
    const draft = document.querySelector<HTMLTextAreaElement>('textarea[id^="note-edit-"]')!;
    draft.value = 'First note, unsaved';

    add('Second note');
    expect(edits()).toHaveLength(2);
    expect(draft.isConnected).toBe(true);
    edits()[1].closest('li')!.querySelector<HTMLButtonElement>('button[aria-label^="删除"]')!.click();
    expect(edits()).toHaveLength(1);
    expect(draft.isConnected).toBe(true);
    expect(draft.value).toBe('First note, unsaved');

    draft.form!.requestSubmit();
    expect(edits()[0].closest('li')!.textContent).toContain('First note, unsaved');
    expect(document.activeElement).toBe(edits()[0]);
  } finally {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

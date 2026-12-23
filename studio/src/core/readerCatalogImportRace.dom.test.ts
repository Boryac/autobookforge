// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

function fixture(title: string) {
  return JSON.stringify({
    version: 1,
    authors: [{ id: 'author', name: '测试作者' }],
    works: [{
      id: 'book', author: 'author', title,
      editions: [{
        id: 'edition', label: '测试版', format: 'web',
        chapters: [{ id: 'chapter', title: '首章', paragraphs: ['测试正文。'] }],
      }],
    }],
  });
}

function delayedFile(size = 64) {
  let resolve!: (value: string) => void;
  let reject!: (error: Error) => void;
  const text = new Promise<string>((yes, no) => { resolve = yes; reject = no; });
  return { file: { size, text: vi.fn(() => text) }, resolve, reject };
}

type FixtureFile = ReturnType<typeof delayedFile>['file'];

it('keeps the newest local catalog and status when an earlier selection finishes later', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#catalog');
  let finishBundle!: (response: { ok: boolean }) => void;
  const pendingBundle = new Promise<{ ok: boolean }>(resolve => { finishBundle = resolve; });
  vi.stubGlobal('fetch', vi.fn(() => pendingBundle));
  const reads: FixtureFile[] = [];
  const aborted: FixtureFile[] = [];
  class ControlledFileReader extends EventTarget {
    static LOADING = 1;
    readyState = 0;
    result: ArrayBuffer | null = null;
    error: Error | null = null;
    onload: (() => void) | null = null;
    onerror: (() => void) | null = null;
    onabort: (() => void) | null = null;
    private file!: FixtureFile;
    readAsArrayBuffer(file: FixtureFile) {
      this.file = file;
      this.readyState = 1;
      reads.push(file);
      void file.text().then(value => {
        if (this.readyState !== 1) return;
        this.readyState = 2;
        this.result = new TextEncoder().encode(value).buffer;
        this.onload?.();
      }, error => {
        if (this.readyState !== 1) return;
        this.readyState = 2;
        this.error = error;
        this.onerror?.();
      });
    }
    abort() {
      if (this.readyState !== 1) return;
      this.readyState = 2;
      aborted.push(this.file);
      this.onabort?.();
    }
  }
  vi.stubGlobal('FileReader', ControlledFileReader);
  try {
    // @ts-ignore The standalone reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const input = document.querySelector<HTMLInputElement>('#import')!;
    const view = document.querySelector('#view')!;
    const status = document.querySelector('#status')!;
    const choose = (file: FixtureFile) => {
      Object.defineProperty(input, 'files', { configurable: true, value: [file] });
      input.dispatchEvent(new Event('change'));
    };
    const oversized = delayedFile(8 * 1024 * 1024 + 1);
    choose(oversized.file);
    expect(oversized.file.text).not.toHaveBeenCalled();
    expect(reads).toEqual([]);

    const malformed = delayedFile();
    choose(malformed.file);
    malformed.resolve('{');
    await vi.waitFor(() => { expect(status.textContent).not.toContain('8 MB'); expect(status.textContent).toMatch(/^无法打开书库：/); });
    const localError = status.textContent;
    finishBundle({ ok: false });
    await pendingBundle;
    expect.soft(status.textContent).toBe(localError);

    const older = delayedFile();
    const second = delayedFile();
    choose(older.file);
    choose(second.file);
    expect.soft(aborted).toEqual([older.file]);
    second.resolve(fixture('第二次选择'));
    await vi.waitFor(() => expect(view.textContent).toContain('第二次选择'));

    older.resolve(fixture('第一次选择'));
    await older.file.text();
    expect.soft(view.textContent).toContain('第二次选择');
    expect.soft(view.textContent).not.toContain('第一次选择');

    const olderFailure = delayedFile();
    const fourth = delayedFile();
    choose(olderFailure.file);
    choose(fourth.file);
    expect.soft(aborted).toEqual([older.file, olderFailure.file]);
    fourth.resolve(fixture('第四次选择'));
    await vi.waitFor(() => expect(view.textContent).toContain('第四次选择'));

    olderFailure.reject(new Error('过期读取失败'));
    await olderFailure.file.text().catch(() => {});
    expect.soft(status.textContent).toBe('已打开本地书库。');
    expect.soft(view.textContent).toContain('第四次选择');
  } finally {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});

// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('adds only an exclusive, EPUB-only verse manifest and clears it on reset', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  vi.useFakeTimers();
  const upload = vi.fn();
  vi.stubGlobal('fetch', vi.fn(async (url: string, options?: RequestInit) => {
    if (url === '/api/upload') upload(options?.body);
    return { ok: true, json: async () => url === '/api/upload' ? { job_id: 'fixture' } : {} };
  }));
  try {
    new Function('document', script + '\nbind();')(document);
    const input = document.querySelector<HTMLInputElement>('#fileInput')!;
    const manifest = document.querySelector<HTMLInputElement>('#authoredVerseFile')!;
    let files = [new File(['fixture'], 'script.json')];
    Object.defineProperty(manifest, 'files', { get: () => files });
    Object.defineProperty(manifest, 'value', { set: () => { files = []; } });
    Object.defineProperty(input, 'files', { value: [new File(['fixture'], 'script.txt')] });
    const click = (selector: string) => document.querySelector<HTMLButtonElement>(selector)!.click();
    click('#segCorrect button[data-value="0"]');
    input.dispatchEvent(new Event('change'));
    const drama = document.querySelector<HTMLInputElement>('#dramaticScriptFile')!;
    let dramaFiles = [new File(['{}'], 'drama.json')];
    Object.defineProperty(drama, 'files', { get: () => dramaFiles });
    input.dispatchEvent(new Event('change'));
    click('#btnStart');
    expect(upload).not.toHaveBeenCalled();
    dramaFiles = [];
    const mobi = document.querySelector<HTMLInputElement>('input[value="mobi"]')!;
    mobi.checked = true;
    click('#btnStart');
    expect(upload).not.toHaveBeenCalled();
    mobi.checked = false;
    click('#btnStart');
    const form = upload.mock.calls[0][0] as FormData;
    expect(form.get('authored_verse_file')).toBe(files[0]);
    expect(form.has('dramatic_script_file')).toBe(false);
    click('#btnReset');
    input.dispatchEvent(new Event('change'));
    click('#btnStart');
    expect((upload.mock.calls[1][0] as FormData).has('authored_verse_file')).toBe(false);
    await vi.advanceTimersByTimeAsync(0);
  } finally {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    document.body.innerHTML = '';
  }
});

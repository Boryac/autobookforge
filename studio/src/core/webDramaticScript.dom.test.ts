// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('adds only an explicitly picked dramatic manifest and clears it on reset', async () => {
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
    const manifest = document.querySelector<HTMLInputElement>('#dramaticScriptFile')!;
    let files = [new File(['fixture'], 'script.json')];
    Object.defineProperty(manifest, 'files', { get: () => files });
    Object.defineProperty(manifest, 'value', { set: () => { files = []; } });
    Object.defineProperty(input, 'files', { value: [new File(['fixture'], 'script.txt')] });
    const click = (selector: string) => document.querySelector<HTMLButtonElement>(selector)!.click();
    click('#segCorrect button[data-value="0"]');
    input.dispatchEvent(new Event('change'));
    const valid = files[0];
    const mobi = document.querySelector<HTMLInputElement>('input[value="mobi"]')!;
    mobi.checked = true;
    click('#btnStart');
    mobi.checked = false;
    click('#segOrnament button[data-value="segment"]');
    click('#btnStart');
    click('#segOrnament button[data-value="chapter"]');
    for (const invalid of [new File([''], 'empty.json'), new File(['oversize'.repeat(3000)], 'big.json'), new File(['fixture'], 'wrong.txt')]) {
      files = [invalid];
      click('#btnStart');
    }
    expect(upload).not.toHaveBeenCalled();
    files = [valid];
    click('#btnStart');
    expect((upload.mock.calls[0][0] as FormData).get('dramatic_script_file')).toBe(files[0]);
    expect((upload.mock.calls[0][0] as FormData).get('correct_level')).toBe('0');
    click('#btnReset');
    input.dispatchEvent(new Event('change'));
    click('#btnStart');
    expect((upload.mock.calls[1][0] as FormData).has('dramatic_script_file')).toBe(false);
    await vi.advanceTimersByTimeAsync(0);
  } finally {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    document.body.innerHTML = '';
  }
});

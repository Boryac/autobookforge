// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('only shows the newest exact preflight and does not request conversion', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  const pending: Array<(value: unknown) => void> = [];
  const uploads: FormData[] = [];
  vi.stubGlobal('fetch', vi.fn((url: string, opts?: RequestInit) => {
    if (url !== '/api/upload') return Promise.resolve({ok: true, json: async () => ({})});
    uploads.push(opts!.body as FormData);
    return new Promise(resolve => pending.push(resolve));
  }));
  try {
    new Function('document', script + '\nbind();')(document);
    const source = document.querySelector<HTMLInputElement>('#fileInput')!;
    const verse = document.querySelector<HTMLInputElement>('#authoredVerseFile')!;
    Object.defineProperty(source, 'files', {value:[new File(['sample'], 'source.txt')]});
    Object.defineProperty(verse, 'files', {value:[new File(['{}'], 'verse.json')]});
    const click = (selector: string) => document.querySelector<HTMLButtonElement>(selector)!.click();
    const status = document.querySelector('#authoredPreflightStatus')!;
    const settle = async () => { for (let i=0; i<5; i++) await Promise.resolve(); };
    source.dispatchEvent(new Event('change', {bubbles:true}));
    click('#btnAuthoredPreflight');
    expect(uploads[0].get('authored_preflight')).toBe('true');
    const mobi = document.querySelector<HTMLInputElement>('input[value="mobi"]')!;
    mobi.checked = true;
    mobi.dispatchEvent(new Event('change', {bubbles:true}));
    pending[0]({ok:true,json:async()=>({message:'old result'})});
    await settle();
    expect(status.textContent).toBe('');
    mobi.checked = false;
    click('#btnAuthoredPreflight');
    pending[1]({ok:true,json:async()=>({message:'current result'})});
    await settle();
    expect(status.textContent).toBe('current result');
    for (const field of ['#inpTitle', '#inpAuthor']) {
      const input = document.querySelector<HTMLInputElement>(field)!;
      input.value = 'changed';
      input.dispatchEvent(new Event('input', {bubbles:true}));
      expect(status.textContent).toBe('');
    }
    expect(uploads).toHaveLength(2);
    expect(uploads.every(form=>form.get('authored_preflight')==='true')).toBe(true);
  } finally {
    vi.unstubAllGlobals();
    document.body.innerHTML = '';
  }
});

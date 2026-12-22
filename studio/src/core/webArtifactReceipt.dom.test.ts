// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('discards a previous receipt and shows only exact current completed job evidence', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  vi.useFakeTimers();
  let job = 'first';
  const pending: Array<(r: unknown) => void> = [];
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    if (url.endsWith('/artifact-receipt')) return new Promise(resolve => pending.push(resolve));
    const data = url === '/api/upload' ? {job_id: job} : url === '/api/jobs/' + job
      ? {id:job,status:'done',result:{book_title:job,output_files:{epub:job+'.epub'}}} : {};
    return {ok:true,json:async()=>data};
  }));
  try {
    new Function('document', script + '\nbind();')(document);
    const click = (sel: string) => document.querySelector<HTMLButtonElement>(sel)!.click();
    const file = document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(file, 'files', {value:[new File(['sample'], 'book.txt')]});
    file.dispatchEvent(new Event('change'));
    click('#btnStart');
    await vi.advanceTimersByTimeAsync(0);
    click('#fileList button');
    job = 'second';
    click('#btnStart');
    await vi.advanceTimersByTimeAsync(0);
    const receipt = (id: string, hex: string) => ({ok:true,json:async()=>({
      schema:'autobookforge.epub-byte-receipt.v1',job_id:id,format:'epub',bytes:123,sha256:hex.repeat(64)
    })});
    pending[0](receipt('first','a'));
    await vi.advanceTimersByTimeAsync(0);
    expect(document.querySelector('#fileList')!.textContent).not.toContain('a'.repeat(64));
    click('#fileList button');
    pending[1](receipt('second','b'));
    await vi.advanceTimersByTimeAsync(0);
    expect(document.querySelector('#fileList [role=status]')!.textContent).toContain('b'.repeat(64));
  } finally {
    vi.unstubAllGlobals();
    vi.useRealTimers();
    document.body.innerHTML = '';
  }
});

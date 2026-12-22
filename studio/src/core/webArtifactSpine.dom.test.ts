// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('requests reading order only explicitly after a receipt and discards outdated titles', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  vi.useFakeTimers();
  let job = 'first';
  const digest = 'a'.repeat(64);
  const requests: string[] = [];
  const pending: Array<(v: unknown) => void> = [];
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    if (url.includes('/artifact-spine')) { requests.push(url); return new Promise(r => pending.push(r)); }
    const data = url === '/api/upload' ? {job_id:job} : url === '/api/jobs/'+job
      ? {id:job,status:'done',result:{output_files:{epub:job+'.epub'}}}
      : url.endsWith('/artifact-receipt') ? {
        schema:'autobookforge.epub-byte-receipt.v1',job_id:job,format:'epub',bytes:321,sha256:digest
      } : {};
    return {ok:true,json:async()=>data};
  }));
  try {
    new Function('document', script + '\nbind();')(document);
    const source = document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['sample'],'fixture.txt')]});
    source.dispatchEvent(new Event('change'));
    const click = (selector: string) => document.querySelector<HTMLButtonElement>(selector)!.click();
    const buttons = (i: number) => document.querySelectorAll<HTMLButtonElement>('#fileList button')[i];
    const flush = () => vi.advanceTimersByTimeAsync(0);
    click('#btnStart'); await flush();
    expect(buttons(1).hidden).toBe(true);
    buttons(0).click(); await flush();
    expect(requests).toHaveLength(0);
    buttons(1).click();
    expect(requests).toEqual(['/api/jobs/first/artifact-spine?sha256='+digest]);
    job = 'second';
    click('#btnStart'); await flush();
    const index = (job_id: string, title: string) => ({ok:true,json:async()=>({
      schema:'autobookforge.epub-spine-index.v1',job_id,sha256:digest,bytes:321,spine:[{ordinal:1,title}],
    })});
    pending[0](index('first','Old title')); await flush();
    expect(document.querySelector('#fileList')!.textContent).not.toContain('Old title');
    buttons(0).click(); await flush();
    buttons(1).click();
    pending[1](index('second','<script>literal title</script>')); await flush();
    const entry = document.querySelector('#fileList ol li')!;
    expect(entry.firstChild?.textContent).toBe('<script>literal title</script>');
    expect(entry.querySelector('script')).toBeNull();
  } finally {
    vi.unstubAllGlobals();
    vi.useRealTimers();
    document.body.innerHTML = '';
  }
});

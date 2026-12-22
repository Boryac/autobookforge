// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('requires explicit ordinal and ignores stale chapter text while using inert iframe', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const digest = 'c'.repeat(64);
  const requests: string[] = [];
  const pending: Array<(r: unknown) => void> = [];
  vi.stubGlobal('fetch',vi.fn(async (url: string) => {
    if (url.includes('/artifact-chapter')) { requests.push(url); return new Promise(r => pending.push(r)); }
    const data = url === '/api/upload' ? {job_id:'job'} : url === '/api/jobs/job'
      ? {id:'job',status:'done',result:{output_files:{epub:'job.epub'}}}
      : url.includes('/artifact-spine') ? {
        schema:'autobookforge.epub-spine-index.v1',job_id:'job',bytes:321,sha256:digest,
        spine:[{ordinal:1,title:'First'},{ordinal:2,title:'Second'}],
      } : url.endsWith('/artifact-receipt') ? {
        schema:'autobookforge.epub-byte-receipt.v1',job_id:'job',format:'epub',bytes:321,sha256:digest,
      } : {};
    return {ok:true,json:async()=>data};
  }));
  try {
    new Function('document', script + '\nbind();')(document);
    const source = document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['sample'],'fixture.txt')]});
    source.dispatchEvent(new Event('change'));
    const flush = () => vi.advanceTimersByTimeAsync(0);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click(); await flush();
    let buttons = document.querySelectorAll<HTMLButtonElement>('#fileList button');
    buttons[0].click(); await flush();
    buttons[1].click(); await flush();
    expect(requests).toHaveLength(0);
    buttons = document.querySelectorAll<HTMLButtonElement>('#fileList ol button');
    buttons[0].click(); buttons[1].click();
    expect(requests.map(s=>s.split('&ordinal=')[1])).toEqual(['1','2']);
    const page = (ordinal:number,title:string) => ({ok:true,json:async()=>({
      schema:'autobookforge.epub-text-preview.v1',job_id:'job',bytes:321,sha256:digest,ordinal,title,html:'<p>'+title+'</p>',
    })});
    pending[1](page(2,'Exact second text')); await flush();
    pending[0](page(1,'Stale first text')); await flush();
    const frame = document.querySelector<HTMLIFrameElement>('#fileList iframe')!;
    expect(frame.title).toBe('Exact second text');
    expect(frame.getAttribute('sandbox')).toBe('');
    expect(frame.srcdoc).toContain("default-src 'none'");
    expect(frame.srcdoc).toContain('<p>Exact second text</p>');
    expect(frame.srcdoc).not.toContain('Stale first text');
  } finally {
    vi.unstubAllGlobals();
    vi.useRealTimers();
    document.body.innerHTML = '';
  }
});

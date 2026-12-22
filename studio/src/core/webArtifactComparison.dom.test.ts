// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('uploads selected baseline only on request and ignores evidence after a changed baseline', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  const digest = 'a'.repeat(64);
  vi.useFakeTimers();
  const bodies: FormData[] = [];
  const pending: Array<(value: unknown) => void> = [];
  vi.stubGlobal('fetch',vi.fn(async (url:string, opts?:RequestInit) => {
    if(url.endsWith('/artifact-compare')) { bodies.push(opts!.body as FormData); return new Promise(r=>pending.push(r)); }
    const data = url==='/api/upload' ? {job_id:'job'} : url==='/api/jobs/job'
      ? {id:'job',status:'done',result:{output_files:{epub:'job.epub'}}}
      : url.endsWith('/artifact-receipt') ? {
        schema:'autobookforge.epub-byte-receipt.v1',job_id:'job',bytes:321,format:'epub',sha256:digest,
      } : {};
    return {ok:true,json:async()=>data};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const source=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['sample'],'fixture.txt')]});
    source.dispatchEvent(new Event('change'));
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    await flush();
    document.querySelector<HTMLButtonElement>('#fileList button')!.click(); await flush();
    const input=document.querySelector<HTMLInputElement>('#fileList input[type=file]')!;
    const button=input.closest('li')!.querySelector<HTMLButtonElement>('button')!;
    let baseline=new File(['first'],'first.epub');
    Object.defineProperty(input,'files',{get:()=>[baseline]});
    input.dispatchEvent(new Event('change'));
    expect(bodies).toHaveLength(0);
    button.click();
    expect(bodies[0].get('baseline')).toBe(baseline);
    expect(bodies[0].get('sha256')).toBe(digest);
    baseline=new File(['other'],'other.epub');
    input.dispatchEvent(new Event('change'));
    button.click();
    const evidence=(mark:string)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-baseline-comparison.v1',job_id:'job',state:'changed',
      candidate_sha256:digest,candidate_bytes:321,baseline_sha256:mark.repeat(64),baseline_bytes:5,
      findings:[{code:'body_text',spine_ordinal:2}],truncated:false,
    })});
    pending[1](evidence('c')); await flush();
    pending[0](evidence('b')); await flush();
    expect(input.closest('li')!.textContent).toContain('c'.repeat(64));
    expect(input.closest('li')!.textContent).toContain('包内正文改变');
    expect(input.closest('li')!.textContent).not.toContain('b'.repeat(64));
  } finally { vi.unstubAllGlobals(); vi.useRealTimers(); document.body.innerHTML=''; }
});

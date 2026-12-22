// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('downloads only an exact user-approved current review paragraph and never sends prose', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const sourceSha = 'c'.repeat(64), paragraphSha = 'd'.repeat(64);
  const pending: Array<(result: unknown) => void> = [];
  const excerptUrls: string[] = [];
  const fixed = {job_id:'job',bytes:999,sha256:sourceSha};
  const digest = vi.fn(async () => new Uint8Array(32).fill(0xdd).buffer);
  vi.stubGlobal('crypto',{subtle:{digest}});
  const create = vi.fn(() => 'blob:public-excerpt');
  const revoke = vi.fn();
  vi.stubGlobal('URL',class extends URL {
    static createObjectURL = create;
    static revokeObjectURL = revoke;
  });
  const clickDownload = vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(() => {});
  vi.stubGlobal('fetch',vi.fn(async (url: string) => {
    if (url.includes('/artifact-review-excerpt')) {
      excerptUrls.push(url); return new Promise(r=>pending.push(r));
    }
    const data = url === '/api/upload' ? {job_id:'job'} : url === '/api/jobs/job' ?
      {id:'job',status:'done',result:{output_files:{epub:'job.epub'}}} : url.includes('/artifact-spine') ?
      {...fixed,schema:'autobookforge.epub-spine-index.v1',spine:[{ordinal:1,title:'Preview'}]} :
      url.includes('/artifact-chapter') ? {...fixed,schema:'autobookforge.epub-text-preview.v1',ordinal:1,title:'Preview',html:'<p>公开内容</p>'} :
      {...fixed,schema:'autobookforge.epub-byte-receipt.v1',format:'epub'};
    return {ok:true,json:async()=>data};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const file=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(file,'files',{value:[new File(['sample'],'review.txt')]});
    file.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click(); await flush();
    const controls=document.querySelectorAll<HTMLButtonElement>('#fileList button');
    controls[0].click(); await flush();
    controls[1].click(); await flush();
    document.querySelector<HTMLButtonElement>('#fileList ol button')!.click(); await flush();
    const area=document.querySelector<HTMLElement>('[data-public-review-excerpt]')!;
    const input=area.querySelector('textarea')!;
    const consent=area.querySelector<HTMLInputElement>('input')!;
    const submit=area.querySelector('button')!;
    input.value='公开内容';
    input.dispatchEvent(new Event('input'));
    submit.click(); await flush();
    expect(excerptUrls).toHaveLength(0);
    consent.click(); submit.click(); await flush();
    expect(excerptUrls[0]).toBe('/api/jobs/job/artifact-review-excerpt?sha256='+sourceSha+'&ordinal=1&paragraph_sha256='+paragraphSha);
    expect(excerptUrls[0]).not.toContain('公开内容');
    input.value='changed';
    input.dispatchEvent(new Event('input'));
    const result={ok:true,json:async()=>({...fixed,schema:'autobookforge.epub-review-excerpt-html.v1',ordinal:1,
      paragraph_sha256:paragraphSha,html:'<!doctype html><p>公开内容</p>'})};
    pending[0](result); await flush();
    expect(create).not.toHaveBeenCalled();
    input.value='公开内容';
    input.dispatchEvent(new Event('input'));
    consent.click(); submit.click(); await flush();
    pending[1](result); await flush();
    expect(create).toHaveBeenCalledTimes(1);
    expect(clickDownload).toHaveBeenCalledTimes(1);
  } finally {
    vi.restoreAllMocks(); vi.unstubAllGlobals(); vi.useRealTimers(); document.body.innerHTML='';
  }
});

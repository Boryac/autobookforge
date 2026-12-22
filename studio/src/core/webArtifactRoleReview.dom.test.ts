// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Node APIs available only to the fixture.
import { Blob as NodeBlob, Buffer } from 'node:buffer';
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('creates a current role round and downloads only the explicit verified ZIP', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  vi.stubGlobal('Blob',NodeBlob);
  const create=vi.fn(()=>'blob:role-round');
  vi.stubGlobal('URL',class extends URL {static createObjectURL=create;static revokeObjectURL=vi.fn();});
  const save=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  const digest='c'.repeat(64), pin='d'.repeat(64);
  let fileDigest=digest;
  const fakeZip=Buffer.from([80,75,3,4,0]);
  const sent:Array<[string,RequestInit|undefined]>=[];
  const pending:Array<(packet:unknown)=>void>=[];
  const response=(data:unknown)=>({ok:true,json:async()=>data});
  vi.stubGlobal('fetch',vi.fn(async (url:string,opts?:RequestInit)=>{
    if(url.includes('/artifact-role-review-round')){
      sent.push([url,opts]);return new Promise(resolve=>pending.push(resolve));
    }
    if(url.endsWith('/artifact-receipt'))return response({schema:'autobookforge.epub-byte-receipt.v1',
      job_id:'job',format:'epub',bytes:123,sha256:fileDigest});
    return response(url==='/api/upload'?{job_id:'job'}:{id:'job',status:'done',result:{output_files:{epub:'book.epub'}}});
  }));
  const packet=(roles:string[])=>response({schema:'autobookforge.web-role-review-round-bundle.v1',job_id:'job',
    sha256:digest,bytes:123,roles,round_sha256:pin,zip_bytes:fakeZip.length,zip_base64:fakeZip.toString('base64'),
    reviewer_identity_verified:false,publication_approved:false});
  try {
    new Function('document',script+'\nbind();')(document);
    const file=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(file,'files',{value:[new File(['chapter'],'source.txt')]});
    file.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();await flush();
    const group=document.querySelector<HTMLElement>('[data-role-review]')!;
    expect(group.hidden).toBe(true);
    document.querySelector<HTMLButtonElement>('#fileList button')!.click();await flush();
    expect(group.hidden).toBe(false);
    const [generate,download]=group.querySelectorAll<HTMLButtonElement>('button');
    const optional=group.querySelector<HTMLInputElement>('input')!;
    const mandatory=['editorial','proofreading','visual'];
    generate.click();
    optional.click();
    pending[0](packet(mandatory));await flush();
    expect(download.hidden).toBe(true);
    generate.click();
    expect(sent[1][1]?.method).toBe('POST');
    expect(decodeURIComponent(sent[1][0])).toBe('/api/jobs/job/artifact-role-review-round?sha256='+digest+
      '&roles=editorial,proofreading,visual,accessibility');
    pending[1](packet([...mandatory,'accessibility']));await flush();
    expect(group.textContent).toContain(pin);
    expect(download.hidden).toBe(false);
    expect(create).not.toHaveBeenCalled();
    download.click();await flush();
    expect(save).toHaveBeenCalledTimes(1);
    const saved=(create.mock.calls as unknown[][])[0][0] as NodeBlob;
    expect(Buffer.from(await saved.arrayBuffer())).toEqual(fakeZip);
    fileDigest='e'.repeat(64);
    download.click();await flush();
    expect(save).toHaveBeenCalledTimes(1);
    expect(download.hidden).toBe(true);
    expect(group.textContent).toContain('当前 EPUB 已改变');
  } finally {
    vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});

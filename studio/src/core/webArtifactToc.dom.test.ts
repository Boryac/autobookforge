// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('checks only exact current TOC links, hides stale results, and never renders package paths', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const digest='a'.repeat(64);
  const requests:string[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string)=>{
    if(url.includes('/artifact-toc-preflight')){
      requests.push(url);
      return new Promise(r=>pending.push(r));
    }
    const data=url==='/api/upload' ? {job_id:'toc'} : url==='/api/jobs/toc' ?
      {id:'toc',status:'done',result:{output_files:{epub:'toc.epub'}}} :
      url.endsWith('/artifact-receipt') ? {schema:'autobookforge.epub-byte-receipt.v1',
        job_id:'toc',format:'epub',bytes:321,sha256:digest} : {};
    return {ok:true,json:async()=>data};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const file=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(file,'files',{value:[new File(['sample'],'source.txt')]});
    file.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const button=(id:string)=>document.querySelector<HTMLButtonElement>(id)!;
    button('#btnStart').click();await flush();
    const panel=document.querySelector<HTMLElement>('[data-epub-toc-preflight]')!;
    const check=panel.querySelector('button')!;
    expect(check.closest('li')!.hidden).toBe(true);
    const receipt=()=>button('#fileList button').click();
    receipt();await flush();
    expect(requests).toHaveLength(0);
    check.click();
    expect(requests).toEqual(['/api/jobs/toc/artifact-toc-preflight?sha256='+digest]);
    const response=(findings:string[],sha=digest)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-local-toc-preflight.v1',job_id:'toc',sha256:sha,bytes:321,
      publication_approved:false,checked:2,ok:findings.length===0,findings,private:'DO NOT ECHO PRIVATE PATH',
    })});
    receipt();await flush();check.click();
    pending[1](response(['missing-or-ambiguous-toc-fragment']));await flush();
    pending[0](response([]));await flush();
    expect(panel.textContent).toContain('目录锚点不存在或不唯一');
    expect(panel.textContent).not.toContain('目标均可解析');
    expect(panel.textContent).not.toContain('DO NOT ECHO PRIVATE PATH');
    expect(panel.textContent).toContain('不构成发布批准');
    check.click();pending[2](response([],'b'.repeat(64)));await flush();
    expect(panel.textContent).toContain('无法核对');
    check.click();pending[3](response(['unknown path: /private/book.xhtml']));await flush();
    expect(panel.textContent).toContain('无法核对');
    expect(panel.textContent).not.toContain('/private/book.xhtml');
    check.click();pending[4](response([]));await flush();
    expect(panel.textContent).toContain('目标均可解析');
  }finally{vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

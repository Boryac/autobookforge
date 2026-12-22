// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('distinguishes absent from pass and rejects stale/private page-list results', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const digest='a'.repeat(64);
  const requests:string[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string)=>{
    if(url.includes('/artifact-page-navigation')){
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
    const panel=document.querySelector<HTMLElement>('[data-epub-page-navigation]')!;
    const check=panel.querySelector('button')!;
    expect(check.closest('li')!.hidden).toBe(true);
    const receipt=()=>button('#fileList button').click();
    receipt();await flush();
    expect(requests).toHaveLength(0);
    check.click();
    expect(requests).toEqual(['/api/jobs/toc/artifact-page-navigation?sha256='+digest]);
    const response=(more:Record<string,unknown>={})=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-page-navigation.v1',job_id:'toc',sha256:digest,bytes:321,
      accessibility_certified:false,state:'not_declared',checked:0,findings:[],
      finding_count:0,findings_truncated:false,...more,
    })});
    pending[0](response());await flush();
    expect(panel.textContent).toContain('\u672a\u58f0\u660e\u9875\u5217\u8868');
    expect(panel.textContent).not.toContain('\u5df2\u6838\u5bf9\u5206\u9875\u76ee\u6807');
    check.click();receipt();await flush();check.click();
    pending[2](response({state:'hold',findings:[{code:'missing_target',entry:1}],finding_count:1}));await flush();
    pending[1](response({state:'pass',checked:1}));await flush();
    expect(panel.textContent).toContain('#1 \u76ee\u6807\u4e0d\u5b58\u5728');
    check.click();
    pending[3](response({state:'hold',findings:[{code:'/private/book.xhtml'}],finding_count:1}));await flush();
    expect(panel.textContent).toContain('\u65e0\u6cd5\u6838\u5bf9');
    expect(panel.textContent).not.toContain('/private/book.xhtml');
    check.click();pending[4](response({state:'pass',checked:1}));await flush();
    expect(panel.textContent).toContain('\u5df2\u6838\u5bf9\u5206\u9875\u76ee\u6807');
  }finally{vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

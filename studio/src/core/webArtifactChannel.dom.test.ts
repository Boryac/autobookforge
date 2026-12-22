// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('runs the generic handoff preset only explicitly for the current receipt', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const create=vi.fn((_blob:Blob)=>'blob:channel-proof');
  vi.stubGlobal('URL',class extends URL {
    static createObjectURL=create;
    static revokeObjectURL=vi.fn();
  });
  const downloadClick=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  let job='first';
  const digest='a'.repeat(64);
  const requests:string[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string)=>{
    if(url.includes('/artifact-channel-preflight')){requests.push(url);return new Promise(r=>pending.push(r));}
    const data=url==='/api/upload'?{job_id:job}:url==='/api/jobs/'+job?{
      id:job,status:'done',result:{output_files:{epub:job+'.epub'}},
    }:url.endsWith('/artifact-receipt')?{
      schema:'autobookforge.epub-byte-receipt.v1',job_id:job,format:'epub',bytes:321,sha256:digest,
    }:{};
    return {ok:true,json:async()=>data};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const source=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['sample'],'source.txt')]});
    source.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const start=()=>document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    const receipt=()=>document.querySelector<HTMLButtonElement>('#fileList button')!.click();
    const preset=()=>[...document.querySelectorAll<HTMLButtonElement>('#fileList button')].find(b=>b.textContent==='检查本地审阅交付')!;
    start();await flush();
    expect(preset().closest('li')!.hidden).toBe(true);
    receipt();await flush();
    expect(requests).toHaveLength(0);
    preset().click();
    expect(requests).toEqual(['/api/jobs/first/artifact-channel-preflight?sha256='+digest+'&preset=local-editorial-epub']);
    job='second';start();await flush();
    const outcome=(job_id:string,state:string)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-channel-preflight.v1',job_id,sha256:digest,bytes:321,preset:'local-editorial-epub',
      state, author:'hidden title', checks:[{id:'size_at_most_16_mib',state, prose:'hidden prose'},
        {id:'first_stored_mimetype',state:'pass'},{id:'local_xhtml_spine',state:'pass'}],
    })});
    pending[0](outcome('first','pass'));await flush();
    expect(document.querySelector('#fileList')!.textContent).not.toContain('本地审阅预设通过');
    receipt();await flush();preset().click();
    pending[1](outcome('second','hold'));await flush();
    expect(preset().closest('li')!.textContent).toContain('本地审阅预设暂缓');
    expect(preset().closest('li')!.textContent).toContain('暂缓：文件不超过 16 MiB');
    expect(preset().closest('li')!.textContent).toContain('没有上传或发布文件');

    const saved=()=>document.querySelector<HTMLButtonElement>('[data-channel-report-download]');
    expect(create).not.toHaveBeenCalled();
    const captured=saved()!;
    captured.click();
    expect(requests[2]).toBe(requests[1]);
    pending[2](outcome('second','hold'));await flush();
    expect(create).toHaveBeenCalledTimes(1);
    expect(downloadClick).toHaveBeenCalledTimes(1);
    const blob=create.mock.calls[0][0];
    vi.useRealTimers();
    const text=await new Promise<string>((resolve,reject)=>{
      const reader=new FileReader();
      reader.onload=()=>resolve(String(reader.result));
      reader.onerror=reject;
      reader.readAsText(blob);
    });
    vi.useFakeTimers();
    expect(JSON.parse(text)).toEqual({
      schema:'autobookforge.epub-channel-preflight.v1',sha256:digest,bytes:321,preset:'local-editorial-epub',state:'hold',
      publication_approved:false,epubcheck_run:false,checks:[{id:'size_at_most_16_mib',state:'hold'},
      {id:'first_stored_mimetype',state:'pass'},{id:'local_xhtml_spine',state:'pass'}],
    });
    captured.click();
    receipt();await flush();
    pending[3](outcome('second','hold'));await flush();
    expect(saved()).toBeNull();
    captured.click();await flush();
    expect(create).toHaveBeenCalledTimes(1);
    expect(requests).toHaveLength(4);
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

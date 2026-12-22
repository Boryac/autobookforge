// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect,it,vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('posts only selected exact metadata digests and ignores stale artifact reports', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  const secret=' Exact Title ', changed='Other exact title', creator='Original Author';
  const a=await webcrypto.subtle.digest('SHA-256',new TextEncoder().encode(secret));
  const b=await webcrypto.subtle.digest('SHA-256',new TextEncoder().encode(changed));
  const c=await webcrypto.subtle.digest('SHA-256',new TextEncoder().encode(creator));
  const hex=(value:ArrayBuffer)=>Array.from(new Uint8Array(value),n=>n.toString(16).padStart(2,'0')).join('');
  vi.useFakeTimers();
  vi.stubGlobal('crypto',{subtle:{digest:async (_:string,data:Uint8Array)=>{
    const value=new TextDecoder().decode(data);
    return new Map([[secret,a],[changed,b],[creator,c]]).get(value);
  }}});
  const fixed={job_id:'job',sha256:'f'.repeat(64),bytes:391};
  const pending:Array<(result:unknown)=>void>=[];
  const sent:Array<{url:string,data:FormData}>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string,options?:RequestInit)=>{
    if(url.includes('/artifact-metadata-review')) {
      sent.push({url,data:options!.body as FormData});
      return new Promise(resolve=>pending.push(resolve));
    }
    const data=url==='/api/upload'?{job_id:'job'}:url==='/api/jobs/job'?
      {id:'job',status:'done',result:{output_files:{epub:'job.epub'}}}:
      {...fixed,schema:'autobookforge.epub-byte-receipt.v1',format:'epub'};
    return {ok:true,json:async()=>data};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const source=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['sample'],'source.txt')]});
    source.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();await flush();
    const receipt=document.querySelector<HTMLButtonElement>('#fileList button')!;
    const panel=document.querySelector<HTMLElement>('[data-metadata-review]')!;
    expect(panel.hidden).toBe(true);
    receipt.click();await flush();
    expect(panel.hidden).toBe(false);
    const fill=(field:string,value:string)=>{
      const input=panel.querySelector<HTMLInputElement>('[data-metadata-field="'+field+'"]')!;
      input.value=value;input.dispatchEvent(new Event('input'));
    };
    const check=panel.querySelector('button')!;
    check.click();await flush();
    expect(sent).toHaveLength(0);
    fill('title',secret);
    check.click();await flush();
    expect(Object.fromEntries(sent[0].data.entries())).toEqual({sha256:fixed.sha256,title_sha256:hex(a)});
    fill('title',changed);
    const response=(checks:Array<{field:string,state:string}>)=>({ok:true,json:async()=>({
      ...fixed,schema:'autobookforge.epub-metadata-review.v1',state:checks.every(check=>check.state==='match')?'match':'hold',
      publication_approved:false,checks,
    })});
    pending[0](response([{field:'title',state:'match'}]));await flush();
    expect(panel.querySelector('ul')!.children).toHaveLength(0);
    fill('creator',creator);check.click();await flush();
    expect(Object.fromEntries(sent[1].data.entries())).toEqual({
      sha256:fixed.sha256,title_sha256:hex(b),creator_sha256:hex(c),
    });
    pending[1](response([{field:'title',state:'ambiguous'},{field:'creator',state:'match'}]));await flush();
    expect(panel.querySelector('ul')!.textContent).toContain('书名：包内有多个声明，未判定');
    expect(panel.querySelector('ul')!.textContent).toContain('署名：一致');
    expect(panel.querySelector('ul')!.textContent).not.toContain(creator);
    receipt.click();await flush();
    expect(panel.querySelector('ul')!.children).toHaveLength(0);
    expect(panel.querySelector('input')!.value).toBe('');
  } finally{vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

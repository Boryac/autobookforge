// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('compares only the explicitly selected paragraph hash and blocks stale or mismatched comparisons', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  const literal='Shared private anchor.';
  const hash=await webcrypto.subtle.digest('SHA-256',new TextEncoder().encode(literal));
  const pin=Array.from(new Uint8Array(hash),n=>n.toString(16).padStart(2,'0')).join('');
  vi.useFakeTimers();
  vi.stubGlobal('crypto',{subtle:{digest:async (_:string,data:Uint8Array)=>{
    expect(new TextDecoder().decode(data)).toBe(literal);
    return hash;
  }}});
  const prior='a'.repeat(64), current='b'.repeat(64), job_id='job';
  const sent:FormData[]=[];
  const pending:Array<(result:unknown)=>void>=[];
  const spine=(sha256:string,bytes:number)=>({schema:'autobookforge.epub-spine-index.v1',sha256,bytes,
    spine:[{ordinal:1,title:'First'},{ordinal:2,title:'Second'}]});
  vi.stubGlobal('fetch',vi.fn(async(url:string, opts?:RequestInit)=>{
    if(url.endsWith('/artifact-compare-anchor')){
      sent.push(opts!.body as FormData);
      return new Promise(resolve=>pending.push(resolve));
    }
    const response=url==='/api/upload'?{job_id}
      :url==='/api/jobs/job'?{id:job_id,status:'done',result:{output_files:{epub:'job.epub'}}}
      :url.endsWith('/artifact-receipt')?{schema:'autobookforge.epub-byte-receipt.v1',job_id,format:'epub',bytes:123,sha256:current}
      :url.endsWith('/artifact-compare')?{schema:'autobookforge.epub-baseline-comparison.v1',job_id,state:'changed',
        findings:[],candidate_sha256:current,candidate_bytes:123,baseline_sha256:prior,baseline_bytes:5}
      :url.endsWith('/artifact-compare-spines')?{schema:'autobookforge.epub-pair-spines.v1',job_id,
        prior:spine(prior,5),current:spine(current,123)}:{};
    return {ok:true,json:async()=>response};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const file=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(file,'files',{value:[new File(['book'],'source.txt')]});
    file.dispatchEvent(new Event('change'));
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();await flush();
    document.querySelector<HTMLButtonElement>('#fileList button')!.click();await flush();
    const oldPick=document.querySelector<HTMLInputElement>('#fileList input[type=file][accept=".epub,application/epub+zip"]')!;
    const old=new File(['prior'],'prior.epub');
    Object.defineProperty(oldPick,'files',{value:[old]});
    const box=oldPick.closest('li')!;
    const button=(label:string)=>[...box.querySelectorAll<HTMLButtonElement>('button')].find(node=>node.textContent===label)!;
    button('对比旧版和当前 EPUB').click();await flush();
    button('选择两版的条目').click();await flush();
    const panel=box.querySelector<HTMLElement>('[data-pair-anchor]')!;
    const view=panel.querySelector('[data-pair-anchor-view]')!;
    const input=panel.querySelector('textarea')!;
    input.value=literal;input.dispatchEvent(new Event('input'));
    const anchor=button('对齐同一段');
    anchor.click();await flush();
    expect(sent).toHaveLength(0);
    const selectors=box.querySelectorAll('select');
    const pick=(i:number,n:string)=>{
      selectors[i].value=n;selectors[i].dispatchEvent(new Event('change'));
    };
    pick(0,'1');pick(1,'2');
    anchor.click();await flush();
    expect(Object.fromEntries(sent[0].entries())).toEqual({baseline:old,sha256:current,prior_sha256:prior,
      prior_ordinal:'1',current_ordinal:'2',paragraph_sha256:pin});
    expect([...sent[0].values()]).not.toContain(literal);
    const result=(ordinal:number,currentSha=current)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-pair-anchor.v1',job_id,paragraph_sha256:pin,visual_equivalence_verified:false,
      prior:{sha256:prior,bytes:5,ordinal,paragraph_ordinal:2,before:{text:'<img src=private>',truncated:false},after:null},
      current:{sha256:currentSha,bytes:123,ordinal:2,paragraph_ordinal:4,before:null,after:{text:'Current next',truncated:true}},
    })});
    pick(0,'2');anchor.click();await flush();
    pending[0](result(1));await flush();
    expect(view.children).toHaveLength(0);
    pending[1](result(2,'c'.repeat(64)));await flush();
    expect(view.children).toHaveLength(0);
    anchor.click();await flush();
    pending[2](result(2));await flush();
    expect([...view.querySelectorAll('mark')].map(el=>el.textContent)).toEqual([literal,literal]);
    expect(view.textContent).toContain('<img src=private>');
    expect(view.querySelector('img')).toBeNull();
    expect(view.textContent).toContain('Current next…');
    oldPick.dispatchEvent(new Event('change'));
    expect(view.children).toHaveLength(0);
    expect(input.value).toBe('');
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

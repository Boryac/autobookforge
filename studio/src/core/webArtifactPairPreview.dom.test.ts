// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('requires separate explicit ordinals and never restores a stale sandbox pair', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const prior='b'.repeat(64), current='c'.repeat(64), job_id='job';
  const states:FormData[]=[];
  const pending:Array<(v:unknown)=>void>=[];
  const spine=(sha256:string,bytes:number)=>({schema:'autobookforge.epub-spine-index.v1',sha256,bytes,
    spine:[{ordinal:1,title:'First'},{ordinal:2,title:'Second'}]});
  vi.stubGlobal('fetch',vi.fn(async (url:string,opts?:RequestInit)=>{
    if(url.endsWith('/artifact-compare-chapters')){states.push(opts!.body as FormData);return new Promise(r=>pending.push(r));}
    const p=url==='/api/upload'?{job_id}:url==='/api/jobs/job'?{id:job_id,status:'done',result:{output_files:{epub:'job.epub'}}}
      :url.endsWith('/artifact-receipt')?{schema:'autobookforge.epub-byte-receipt.v1',job_id,format:'epub',bytes:123,sha256:current}
      :url.endsWith('/artifact-compare')?{schema:'autobookforge.epub-baseline-comparison.v1',job_id,state:'changed',findings:[],
        candidate_sha256:current,candidate_bytes:123,baseline_sha256:prior,baseline_bytes:5}
      :url.endsWith('/artifact-compare-spines')?{schema:'autobookforge.epub-pair-spines.v1',job_id,prior:spine(prior,5),current:spine(current,123)}:{};
    return {ok:true,json:async()=>p};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const file=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(file,'files',{value:[new File(['book'],'source.txt')]});
    file.dispatchEvent(new Event('change'));
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();await flush();
    document.querySelector<HTMLButtonElement>('#fileList button')!.click();await flush();
    const baseline=document.querySelector<HTMLInputElement>('#fileList input[type=file][accept=".epub,application/epub+zip"]')!;
    const picked=new File(['old e'],'prior.epub');
    Object.defineProperty(baseline,'files',{value:[picked]});
    const box=baseline.closest('li')!;
    const click=(label:string)=>[...box.querySelectorAll<HTMLButtonElement>('button')].find(x=>x.textContent===label)!.click();
    click('对比旧版和当前 EPUB');await flush();
    click('选择两版的条目');await flush();
    const selectors=box.querySelectorAll('select');
    expect([selectors[0].value,selectors[1].value]).toEqual(['','']);
    click('并排查看文字结构');expect(states).toHaveLength(0);
    const select=(i:number,n:string)=>{selectors[i].value=n;selectors[i].dispatchEvent(new Event('change'));};
    select(0,'1');select(1,'2');click('并排查看文字结构');
    expect(states[0].get('baseline')).toBe(picked);
    expect(states[0].get('prior_sha256')).toBe(prior);
    expect(states[0].get('sha256')).toBe(current);
    expect(states[0].get('prior_ordinal')).toBe('1');
    expect(states[0].get('current_ordinal')).toBe('2');
    select(0,'2');click('并排查看文字结构');
    const preview=(ordinal:number,sha256:string,bytes:number,title:string)=>({
      schema:'autobookforge.epub-text-preview.v1',ordinal,sha256,bytes,title,html:'<p>'+title+'</p>',
    });
    const response=(oldOrdinal:number, oldTitle:string)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-pair-preview.v1',job_id,
      prior:preview(oldOrdinal,prior,5,oldTitle),current:preview(2,current,123,'Current text'),
    })});
    pending[1](response(2,'Newest prior'));await flush();
    pending[0](response(1,'Stale prior'));await flush();
    const frames=[...box.querySelectorAll('iframe')];
    expect(frames.map(x=>x.title)).toEqual(['Newest prior','Current text']);
    expect(frames.every(x=>x.getAttribute('sandbox')===''&&x.srcdoc.includes("default-src 'none'"))).toBe(true);
  } finally {vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

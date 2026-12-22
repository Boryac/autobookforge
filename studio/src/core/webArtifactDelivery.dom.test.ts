// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('runs a receipt-bound delivery summary with optional ISBN and ignores superseded input', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const job_id='job',sha256='a'.repeat(64);
  const pending:Array<(v:unknown)=>void>=[];
  const forms:FormData[]=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string,opts?:RequestInit)=>{
    if(url.endsWith('/artifact-delivery-preflight')){forms.push(opts!.body as FormData);return new Promise(r=>pending.push(r));}
    const data=url==='/api/upload'?{job_id}:url==='/api/jobs/job'?{id:job_id,status:'done',result:{output_files:{epub:'job.epub'}}}
      :url.endsWith('/artifact-receipt')?{schema:'autobookforge.epub-byte-receipt.v1',job_id,sha256,bytes:321,format:'epub'}:{};
    return {ok:true,json:async()=>data};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const source=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['source'],'source.txt')]});
    source.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();await flush();
    const submit=[...document.querySelectorAll<HTMLButtonElement>('#fileList button')]
      .find(button=>button.textContent==='运行交付总预检')!;
    const box=submit.closest('li')!;
    expect(box.hidden).toBe(true);
    document.querySelector<HTMLButtonElement>('#fileList button')!.click();await flush();
    const input=box.querySelector('input')!;
    const replace=(v:string)=>{input.value=v;input.dispatchEvent(new Event('input'));};
    expect(forms).toHaveLength(0);
    replace('9780306406157 9780140328721');submit.click();expect(forms).toHaveLength(0);
    replace('');submit.click();
    expect(forms[0].has('expected_isbn13')).toBe(false);
    expect(forms[0].get('sha256')).toBe(sha256);
    replace('978-0-306-40615-7');submit.click();
    expect(forms[1].get('expected_isbn13')).toBe('9780306406157');
    const result=(optional:boolean)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-delivery-preflight.v1',job_id,sha256,bytes:321,
      receipt:{state:'pass'},channel:{preset:'local-editorial-epub',state:'pass'},
      accessibility:{state:'pass',findings:0,not_checked:0},
      isbn:optional?{state:'ambiguous',expected_isbn13:'9780306406157'}:{state:'skipped'},
      state:optional?'hold':'pass',
    })});
    pending[1](result(true));await flush();
    pending[0](result(false));await flush();
    expect(box.textContent).toContain('本地交付预检暂缓');
    expect(box.textContent).toContain('ISBN：存在多个或歧义声明');
    expect(box.textContent).not.toContain('未填写，未检查');
    expect(box.textContent).toContain('不会自动修复、上传或发布');
  }finally{vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('validates the user-entered check digit and never restores an old ISBN result', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const job_id='job',sha256='a'.repeat(64);
  const pending:Array<(v:unknown)=>void>=[];
  const forms:FormData[]=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string,opts?:RequestInit)=>{
    if(url.endsWith('/artifact-isbn-review')){forms.push(opts!.body as FormData);return new Promise(r=>pending.push(r));}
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
    document.querySelector<HTMLButtonElement>('#fileList button')!.click();await flush();
    const input=document.querySelector<HTMLInputElement>('#fileList input[inputmode=numeric]')!;
    const box=input.closest('li')!;
    const submit=box.querySelector<HTMLButtonElement>('button')!;
    const replace=(v:string)=>{input.value=v;input.dispatchEvent(new Event('input'));};
    replace('9780306406158');submit.click();expect(forms).toHaveLength(0);
    replace('978-0-306-40615-7');submit.click();
    expect(forms[0].get('expected_isbn13')).toBe('9780306406157');
    expect(forms[0].get('sha256')).toBe(sha256);
    replace('9780140328721');submit.click();
    const result=(expected_isbn13:string,state:string)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-isbn-review.v1',job_id,bytes:321,sha256,expected_isbn13,state,
    })});
    pending[1](result('9780140328721','missing'));await flush();
    pending[0](result('9780306406157','match'));await flush();
    expect(box.querySelector('[role=status]')!.textContent).toContain('9780140328721：包内没有明确的 ISBN 声明');
    expect(box.querySelector('[role=status]')!.textContent).not.toContain('9780306406157');
  } finally {vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

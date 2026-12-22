// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('checks only the current verified EPUB and keeps language findings separate from six-rule advice', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const digest='a'.repeat(64);
  const requests:string[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string)=>{
    if(url.includes('/artifact-spine-language')){
      requests.push(url);
      return new Promise(r=>pending.push(r));
    }
    const data=url==='/api/upload' ? {job_id:'exact'} : url==='/api/jobs/exact' ?
      {id:'exact',status:'done',result:{output_files:{epub:'exact.epub'}}} :
      url.endsWith('/artifact-receipt') ? {schema:'autobookforge.epub-byte-receipt.v1',
        job_id:'exact',format:'epub',bytes:321,sha256:digest} : {};
    return {ok:true,json:async()=>data};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const file=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(file,'files',{value:[new File(['sample'],'source.txt')]});
    file.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const pick=(id:string)=>document.querySelector<HTMLButtonElement>(id)!;
    pick('#btnStart').click();await flush();
    const scope=document.querySelector<HTMLElement>('[data-spine-language]')!;
    const check=scope.querySelector('button')!;
    expect(check.closest('li')!.hidden).toBe(true);
    expect(document.querySelector('#fileList')!.textContent).toContain('检查包内无障碍线索');
    const receipt=()=>pick('#fileList button').click();
    receipt();await flush();
    expect(requests).toHaveLength(0);
    check.click();
    expect(requests).toEqual(['/api/jobs/exact/artifact-spine-language?sha256='+digest]);
    const result=(state:'hold'|'pass',sha=digest)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-spine-language-advisory.v1',job_id:'exact',sha256:sha,bytes:321,
      spine_documents:3,state,accessibility_certified:false,
      checks:[{id:'spine_document_language',examined:3,state,findings:state==='hold'?1:0,not_checked:0,
        locations:state==='hold'?[{scope:'spine',spine_ordinal:2,tag:'html',tag_ordinal:1,
          private:'author supplied content not for display'}]:[],locations_truncated:false}],
    })});
    receipt();await flush();
    check.click();
    pending[1](result('hold'));await flush();
    pending[0](result('pass'));await flush();
    expect(scope.textContent).toContain('阅读顺序第 2 项');
    expect(scope.textContent).toContain('不构成无障碍认证');
    expect(scope.textContent).not.toContain('author supplied content');
    expect(scope.textContent).not.toContain('未发现问题');
    check.click();pending[2](result('pass','b'.repeat(64)));await flush();
    expect(scope.textContent).toContain('无法核对');
    expect(scope.textContent).not.toContain('阅读顺序第 2 项');
    check.click();pending[3](result('pass'));await flush();
    expect(scope.textContent).toContain('未发现问题');
  }finally{vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('checks only the selected bounded table manifest and discards stale check results', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const requests:FormData[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string, options?:RequestInit)=>{
    if(url==='/api/upload'){
      const form=options!.body as FormData;
      requests.push(form);
      if(form.has('authored_preflight'))return new Promise(resolve=>pending.push(resolve));
      return {ok:true,json:async()=>({job_id:'table-job'})};
    }
    return {ok:true,json:async()=>url==='/api/jobs/table-job'?
      {id:'table-job',status:'done',result:{output_files:{epub:'table.epub'}}}:{}};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const set=(id:string, files:File[])=>{
      const input=document.querySelector<HTMLInputElement>(id)!;
      Object.defineProperty(input,'files',{value:files,configurable:true});
      input.dispatchEvent(new Event('change',{bubbles:true}));
      return input;
    };
    const text=new File(['Caption\nHead | Value\nRow | Measurement'],'source.txt');
    const manifest=(name:string)=>new File([JSON.stringify({chapter_index:0,caption:'Caption',header:['Head','Value'],
      rows:[['Row','Measurement']]})],name,{type:'application/json'});
    set('#fileInput',[text]);
    document.querySelector<HTMLButtonElement>('#segStyle [data-value="registryfolio"]')!.click();
    expect(document.querySelector('#layoutPickManifest')?.getAttribute('aria-controls')).toBe('referenceTableFile');
    const check=document.querySelector<HTMLButtonElement>('#layoutCheckManifest')!;
    const status=document.querySelector<HTMLElement>('#authoredPreflightStatus')!;
    set('#referenceTableFile',[manifest('one.json')]);check.click();
    set('#referenceTableFile',[manifest('two.json')]);check.click();
    expect(requests.map(form=>(form.get('reference_table_file') as File).name)).toEqual(['one.json','two.json']);
    expect(requests.every(form=>form.get('style')==='registryfolio'&&form.get('authored_preflight')==='true')).toBe(true);
    pending[0]({ok:true,json:async()=>({message:'outdated'})});
    await vi.advanceTimersByTimeAsync(0);
    expect(status.textContent).not.toContain('outdated');
    pending[1]({ok:true,json:async()=>({message:'exact table match, no EPUB'})});
    await vi.advanceTimersByTimeAsync(0);
    expect(status.textContent).toContain('exact table match, no EPUB');

    set('#scholarlyNoteFile',[new File(['{}'],'other.json')]);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    expect(requests).toHaveLength(2);
    set('#scholarlyNoteFile',[]);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(requests).toHaveLength(3);
    expect(requests[2].get('style')).toBe('registryfolio');
    expect((requests[2].get('reference_table_file') as File).name).toBe('two.json');
    expect(requests[2].has('authored_preflight')).toBe(false);
  } finally {
    vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});

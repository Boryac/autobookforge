// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('uses the standalone system-panel schema field with a separate no-export preflight', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const posted:FormData[]=[];
  const pending:Array<(result:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string,options?:RequestInit)=>{
    if(url==='/api/upload'){
      const form=options!.body as FormData;posted.push(form);
      if(form.has('authored_preflight')) return new Promise(resolve=>pending.push(resolve));
      return {ok:true,json:async()=>({job_id:'panel-job'})};
    }
    return {ok:true,json:async()=>url==='/api/jobs/panel-job'?{id:'panel-job',status:'done',result:{output_files:{epub:'panel.epub'}}}:{}};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const set=(id:string,files:File[])=>{
      const input=document.querySelector<HTMLInputElement>(id)!;
      Object.defineProperty(input,'files',{value:files,configurable:true});
      input.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const panel=(name:string)=>new File([JSON.stringify({chapter_index:0,chapter_title:'第一章',title:'提示',rows:['一行']})],name);
    document.querySelector<HTMLButtonElement>('#segStyle [data-value="lightserial"]')!.click();
    const chooser=document.querySelector<HTMLButtonElement>('#layoutPickManifest')!;
    expect(chooser.getAttribute('aria-controls')).toBe('systemPanelFile');
    const check=document.querySelector<HTMLButtonElement>('#layoutCheckManifest')!;
    expect(check.disabled).toBe(true);
    const start=document.querySelector<HTMLButtonElement>('#btnStart')!;
    const status=document.querySelector<HTMLElement>('#authoredPreflightStatus')!;
    set('#fileInput',[new File(['第一章\n提示\n一行'],'source.txt')]);
    set('#systemPanelFile',[new File(['x'.repeat(12*1024+1)],'large.json')]);check.click();
    expect(posted).toHaveLength(0);
    set('#systemPanelFile',[panel('original.json')]);check.click();
    set('#systemPanelFile',[panel('changed.json')]);check.click();
    expect(posted.map(form=>(form.get('authored_system_panel_file') as File).name)).toEqual(['original.json','changed.json']);
    expect(posted.every(form=>form.get('authored_preflight')==='true' && form.get('style')==='lightserial')).toBe(true);
    pending[0]({ok:true,json:async()=>({message:'old panel'})});
    await vi.advanceTimersByTimeAsync(0);
    expect(status.textContent).not.toContain('old panel');
    pending[1]({ok:true,json:async()=>({message:'no-export panel matched'})});
    await vi.advanceTimersByTimeAsync(0);
    expect(status.textContent).toContain('no-export panel matched');
    set('#referenceTableFile',[new File(['{}'],'table.json')]);
    start.click();
    expect(posted).toHaveLength(2);
    set('#referenceTableFile',[]);start.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(posted).toHaveLength(3);
    expect((posted[2].get('authored_system_panel_file') as File).name).toBe('changed.json');
    expect(posted[2].has('reference_table_file')).toBe(false);
    expect(posted[2].has('authored_preflight')).toBe(false);
  } finally {
    vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});

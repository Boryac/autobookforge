// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('routes Taleschat to an exact standalone dialogue manifest and discards stale matching', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const sent:FormData[]=[];
  const pending:Array<(result:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string,options?:RequestInit)=>{
    if(url==='/api/upload'){
      const form=options!.body as FormData;sent.push(form);
      if(form.has('authored_preflight'))return new Promise(resolve=>pending.push(resolve));
      return {ok:true,json:async()=>({job_id:'chat'})};
    }
    return {ok:true,json:async()=>url==='/api/jobs/chat'?{id:'chat',status:'done',result:{output_files:{epub:'chat.epub'}}}:{}};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const set=(id:string,files:File[])=>{
      const input=document.querySelector<HTMLInputElement>(id)!;
      Object.defineProperty(input,'files',{value:files,configurable:true});
      input.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const chat=(name:string)=>new File([JSON.stringify({chapter_index:0,turns:[
      {speaker:'一',message:'首句',side:'left'},{speaker:'二',message:'次句',side:'right'}]})],name);
    set('#fileInput',[new File(['一\n首句\n二\n次句'],'chat.txt')]);
    document.querySelector<HTMLButtonElement>('#segStyle [data-value="taleschat"]')!.click();
    expect(document.querySelector('#layoutPickManifest')?.getAttribute('aria-controls')).toBe('authoredChatFile');
    const check=document.querySelector<HTMLButtonElement>('#layoutCheckManifest')!;
    const status=document.querySelector<HTMLElement>('#authoredPreflightStatus')!;
    expect(check.disabled).toBe(true);
    set('#authoredChatFile',[chat('original.json')]);check.click();
    set('#authoredChatFile',[chat('latest.json')]);check.click();
    expect(sent.map(form=>(form.get('authored_chat_file') as File).name)).toEqual(['original.json','latest.json']);
    expect(sent.every(form=>form.get('style')==='taleschat'&&form.get('authored_preflight')==='true')).toBe(true);
    pending[0]({ok:true,json:async()=>({message:'stale'})});await vi.advanceTimersByTimeAsync(0);
    expect(status.textContent).not.toContain('stale');
    pending[1]({ok:true,json:async()=>({message:'matched only, no EPUB'})});await vi.advanceTimersByTimeAsync(0);
    expect(status.textContent).toContain('matched only, no EPUB');
    set('#authoredCompositionFile',[new File(['{}'],'composition.json')]);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    expect(sent).toHaveLength(2);
    set('#authoredCompositionFile',[]);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(sent).toHaveLength(3);
    expect(sent[2].has('authored_preflight')).toBe(false);
    expect((sent[2].get('authored_chat_file') as File).name).toBe('latest.json');
  } finally {
    vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});

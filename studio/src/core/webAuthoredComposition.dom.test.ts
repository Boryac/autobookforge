// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('requires a fresh exact composition dry-run plus explicit approval and submits all named children', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const posted:FormData[]=[];
  const pending:Array<(result:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string,options?:RequestInit) => {
    if (url==='/api/upload') {
      const form=options!.body as FormData;
      posted.push(form);
      if(form.has('authored_preflight')) return new Promise(resolve=>pending.push(resolve));
      return {ok:true,json:async()=>({job_id:'composed'})};
    }
    return {ok:true,json:async()=>url==='/api/jobs/composed' ?
      {id:'composed',status:'done',result:{output_files:{epub:'composed.epub'}}} : {}};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const set=(sel:string,files:File[])=>{
      const input=document.querySelector<HTMLInputElement>(sel)!;
      Object.defineProperty(input,'files',{value:files,configurable:true});
      input.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const reply=(token:string)=>({ok:true,json:async()=>({ready:true,message:'选段匹配通过，未生成 EPUB。',
      composition_approval:token.repeat(64)})});
    const plan=new File([JSON.stringify({schema:'autobookforge.authored-composition.v2',placements:[
      {chapter_title:'第一章',kind:'epigraph',selection:'quote.json'},
      {chapter_title:'第一章',kind:'verse',selection:'verse.json'}
    ]})],'main.json');
    const child=(name:string,text:string)=>new File([text],name);
    const children=[child('quote.json','{"selection":"A"}'),child('verse.json','{"selection":"B"}')];
    const changed=[children[0],child('verse.json','{"selection":"Changed"}')];
    const start=document.querySelector<HTMLButtonElement>('#btnStart')!;
    const check=document.querySelector<HTMLButtonElement>('#btnAuthoredPreflight')!;
    const label=document.querySelector<HTMLElement>('#compositionApprovalLabel')!;
    const confirm=document.querySelector<HTMLInputElement>('#compositionApprovalCheck')!;
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    set('#fileInput',[new File(['sample'],'book.txt')]);
    set('#authoredCompositionFile',[plan]);
    set('#authoredCompositionChildren',children);
    start.click();
    expect(posted).toHaveLength(0);
    check.click();
    set('#authoredCompositionChildren',changed);
    check.click();
    expect(posted).toHaveLength(2);
    pending[0](reply('a'));await flush();
    expect(label.hidden).toBe(true);
    pending[1](reply('b'));await flush();
    expect(label.hidden).toBe(false);
    expect(confirm.checked).toBe(false);
    start.click();
    expect(posted).toHaveLength(2);
    confirm.click();
    const author=document.querySelector<HTMLInputElement>('#inpAuthor')!;
    author.value='changed option';
    author.dispatchEvent(new Event('input',{bubbles:true}));
    expect(label.hidden).toBe(true);
    start.click();
    expect(posted).toHaveLength(2);
    check.click();
    pending[2](reply('c'));await flush();
    confirm.click();start.click();await flush();
    expect(posted).toHaveLength(4);
    const exported=posted[3];
    expect(exported.has('authored_preflight')).toBe(false);
    expect(exported.get('composition_approval')).toBe('c'.repeat(64));
    expect(exported.get('composition_confirmed')).toBe('true');
    expect((exported.get('authored_composition_file') as File).name).toBe('main.json');
    expect(exported.getAll('authored_composition_children').map(item=>(item as File).name)).toEqual(['quote.json','verse.json']);
  } finally {
    vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});

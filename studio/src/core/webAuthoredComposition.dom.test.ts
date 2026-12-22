// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it.each([
  {style:'literary',kinds:['epigraph','verse'],names:['quote.json','verse.json']},
  {style:'transcriptfolio',kinds:['chat','sidenote'],names:['chat.json','note.json']},
])('requires current exact $style composition and explicit approval before submitting both children', async ({style,kinds,names}) => {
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
    const plan=new File([JSON.stringify({schema:'autobookforge.authored-composition.v2',placements:
      kinds.map((kind,index)=>({chapter_title:'第一章',kind,selection:names[index]}))
    })],'main.json');
    const child=(name:string,text:string)=>new File([text],name);
    const children=[child(names[0],'{"selection":"A"}'),child(names[1],'{"selection":"B"}')];
    const changed=[children[0],child(names[1],'{"selection":"Changed"}')];
    const start=document.querySelector<HTMLButtonElement>('#btnStart')!;
    const check=document.querySelector<HTMLButtonElement>('#btnAuthoredPreflight')!;
    const label=document.querySelector<HTMLElement>('#compositionApprovalLabel')!;
    const confirm=document.querySelector<HTMLInputElement>('#compositionApprovalCheck')!;
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    set('#fileInput',[new File(['sample'],'book.txt')]);
    if(style==='transcriptfolio'){
      document.querySelector<HTMLButtonElement>('#segStyle [data-value="transcriptfolio"]')!.click();
      const choose=document.querySelector<HTMLButtonElement>('#layoutPickManifest')!;
      expect(choose.getAttribute('aria-controls')).toBe('compositionUpload');
      expect(document.querySelector('#layoutStructureHint')!.textContent).toContain('不会推断说话人');
      choose.click();
      expect(document.querySelector<HTMLDetailsElement>('#compositionUpload')!.open).toBe(true);
    }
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
    expect(exported.get('style')).toBe(style);
    expect(exported.get('composition_approval')).toBe('c'.repeat(64));
    expect(exported.get('composition_confirmed')).toBe('true');
    expect((exported.get('authored_composition_file') as File).name).toBe('main.json');
    expect(exported.getAll('authored_composition_children').map(item=>(item as File).name)).toEqual(names);
  } finally {
    vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});

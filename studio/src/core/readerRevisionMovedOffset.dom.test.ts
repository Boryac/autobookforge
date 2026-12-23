// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Vitest uses Node’s WebCrypto.
import {webcrypto} from 'node:crypto';
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';
// @ts-ignore Reader ESM is used directly.
import {generateRevisionDelta} from '../../../web/reader/revisionDelta.mjs';

it('asks before following a uniquely moved paragraph from a removed chapter at the same saved offset',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/work/old/removed');
  vi.stubGlobal('crypto',webcrypto);
  const original='OPENING '+ 'a'.repeat(430)+' KEEP THIS POSITION '+ 'z'.repeat(1000);
  const chapter=(id:string,paragraphs:string[])=>({id,title:id,paragraphs});
  const make=(id:string,chapters:ReturnType<typeof chapter>[],supersedes?:string)=>({version:1,
    authors:[{id:'author',name:'Fixture'}],works:[{id:'work',title:'Synthetic',author:'author',
      editions:[{id,label:id,format:'web',sample:false,chapters,supersedes}]}]});
  const old=make('old',[chapter('removed',[original]),chapter('other',['Unrelated'])]);
  const good=await generateRevisionDelta(old,make('new',[
    chapter('fallback',['Not the new chapter']),chapter('moved',['New introduction.',original])],'old'),'full');
  const ambiguous=await generateRevisionDelta(old,make('ambiguous',[
    chapter('fallback',[original]),chapter('moved',[original])],'old'),'full');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(old))));
  const scroll=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const prose=()=>document.querySelector('.prose')?.textContent;
    await vi.waitFor(()=>expect(prose()).toContain('OPENING'));
    const mode=document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value='compact';mode.dispatchEvent(new Event('change'));
    const [prev,next]=document.querySelectorAll<HTMLButtonElement>('.pager button');
    next.click();expect(prose()).toContain('KEEP THIS POSITION');expect(prose()).not.toContain('OPENING');
    const input=[...document.querySelectorAll<HTMLInputElement>('input[type=file]')].find(el=>el.getAttribute('aria-label')?.includes('修订'))!;
    const find=()=>document.querySelector<HTMLButtonElement>('[data-revision-find-moved]')!;
    const go=()=>document.querySelector<HTMLButtonElement>('[data-revision-go-moved]')!;
    const stage=async (patch:unknown)=>{
      const data=JSON.stringify(patch);
      input.closest('details')!.open=true;
      const bytes=new TextEncoder().encode(data);
      Object.defineProperty(input,'files',{configurable:true,value:[{size:bytes.byteLength,arrayBuffer:async()=>bytes.buffer}]});
      input.dispatchEvent(new Event('change'));
      await vi.waitFor(()=>expect(find()).not.toBeNull());
    };
    const oldRoute=location.hash;
    await stage(ambiguous);find().click();expect(go().hidden).toBe(true);expect(location.hash).toBe(oldRoute);
    await stage(good);find().click();expect(go().hidden).toBe(false);expect(location.hash).toBe(oldRoute);
    next.click();go().click();expect(go().hidden).toBe(true);expect(location.hash).toBe(oldRoute);
    prev.click();find().click();
    expect(go().hidden).toBe(false);expect(location.hash).toBe(oldRoute);
    expect(document.querySelector('[data-revision-moved-status]')?.textContent).toContain('moved');
    go().click();
    await vi.waitFor(()=>expect(document.activeElement?.getAttribute('data-paragraph')).toBe('2'));
    expect(location.hash).toBe('#read/work/new/moved');
    expect(prose()).toContain('KEEP THIS POSITION');
    expect(prose()).not.toContain('OPENING');
  }finally{
    if(scroll)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',scroll);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});

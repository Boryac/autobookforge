// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('explicitly continues at the same exact original offset in a loaded declared revision or predecessor',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/book/old/ch');
  const original='START OF PARAGRAPH '+ 'a'.repeat(430) +' RESUME THIS SECTION '+ 'b'.repeat(430) +' END';
  const edition=(id:string,paragraphs:string[],supersedes?:string,sample=false)=>({
    id,label:id,format:'web',sample,supersedes,chapters:[{id:'ch',title:'Chapter',paragraphs}],
  });
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',title:'Book',author:'author',editions:[
    edition('old',[original]),edition('new',['Inserted short paragraph.',original],'old'),
    edition('ambiguous',[original,original],'old'),edition('edited',['Changed '+original],'old'),
    edition('trial',[original],'old',true),edition('unrelated',[original]),
    edition('trial-origin',[original],undefined,true),
    edition('bad-base',[original],'trial-origin'),edition('bad-next',[original],'bad-base'),
  ]}]};
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(raw)));
  vi.stubGlobal('fetch',fetcher);
  const scroll=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const button=(id:string)=>document.querySelector<HTMLButtonElement>('[data-reader-loaded-revision-resume="'+id+'"]')!;
    const prose=()=>document.querySelector('.prose')?.textContent;
    const open=(id:string)=>{
      const control=button(id);
      control.closest('details')!.open=true;
      return control;
    };
    await vi.waitFor(()=>expect(button('new')).toBeTruthy());
    expect(button('trial')).toBeNull();expect(button('unrelated')).toBeNull();
    open('new').click();
    expect(location.hash).toBe('#read/book/old/ch');
    expect(button('new').parentElement?.querySelector('[role=status]')?.textContent).toMatch(/\u5206\u9875/);
    const mode=document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value='compact';mode.dispatchEvent(new Event('change'));
    document.querySelectorAll<HTMLButtonElement>('.pager button')[1].click();
    expect(prose()).toContain('RESUME THIS SECTION');
    for(const target of ['ambiguous','edited']){
      open(target).click();
      expect(location.hash).toBe('#read/book/old/ch');
      expect(button(target).parentElement?.querySelector('[role=status]')?.textContent).toMatch(/\u65e0\u6cd5/);
    }
    const stale=open('new');
    stale.click();
    await vi.waitFor(()=>expect(document.activeElement?.getAttribute('data-paragraph')).toBe('2'));
    expect(location.hash).toBe('#read/book/new/ch');
    expect(prose()).toContain('RESUME THIS SECTION');
    expect(prose()).not.toContain('START OF PARAGRAPH');
    stale.click();
    expect(location.hash).toBe('#read/book/new/ch');
    open('old').click();
    await vi.waitFor(()=>expect(document.activeElement?.getAttribute('data-paragraph')).toBe('1'));
    expect(location.hash).toBe('#read/book/old/ch');
    expect(prose()).toContain('RESUME THIS SECTION');
    expect(prose()).not.toContain('START OF PARAGRAPH');
    history.replaceState(null,'','#read/book/bad-base/ch');
    window.dispatchEvent(new Event('hashchange'));
    expect(button('bad-next')).toBeNull();
    expect(document.querySelector('[data-revision-text-compare]')).toBeNull();
    history.replaceState(null,'','#read/book/bad-next/ch');
    window.dispatchEvent(new Event('hashchange'));
    expect(button('bad-base')).toBeNull();
    expect(document.querySelector('[data-previous-edition]')).toBeNull();
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(scroll)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',scroll);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
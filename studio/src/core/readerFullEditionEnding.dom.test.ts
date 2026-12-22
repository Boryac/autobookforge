// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('shows a truthful full-edition boundary and restarts the exact edition from the actual beginning',async()=>{
  const chapter=(id:string,text:string)=>({id,title:id,paragraphs:[text]});
  const first=chapter('opening','BEGINNING '+ 'a'.repeat(650)+' SAVED FIRST CHAPTER PAGE');
  const last=chapter('ending','LAST CHAPTER START '+ 'z'.repeat(650)+' END OF FULL EDITION');
  const data={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',author:'author',title:'Book',editions:[
    {id:'full',label:'Full',format:'web',sample:false,chapters:[first,last]},
    {id:'single',label:'Single chapter',format:'web',sample:false,chapters:[first]},
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/book/full/opening');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(data)));
  vi.stubGlobal('fetch',fetcher);
  const scroll=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  const go=(hash:string)=>{
    history.replaceState(null,'',hash);
    window.dispatchEvent(new Event('hashchange'));
  };
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const mode=()=>document.querySelector<HTMLSelectElement>('.pager select')!;
    const prose=()=>document.querySelector('.prose')?.textContent;
    const notice=()=>document.querySelector<HTMLElement>('.full-edition-end');
    const next=()=>document.querySelectorAll<HTMLButtonElement>('.pager .link-row button')[1];
    const status=()=>document.querySelector('.pager [role=status]')?.textContent;
    await vi.waitFor(()=>expect(mode()).not.toBeNull());
    mode().value='compact';mode().dispatchEvent(new Event('change'));
    next().click();
    expect(prose()).toContain('SAVED FIRST CHAPTER PAGE');
    expect(notice()).toBeNull();
    expect(status()).not.toContain('\u5f53\u524d\u7248\u672b\u5c3e');
    go('#read/book/full/ending');
    expect(notice()?.hidden).toBe(true);
    expect(status()).toBe('');
    next().focus();next().click();
    expect(prose()).toContain('END OF FULL EDITION');
    expect(document.activeElement).toBe(next());
    expect(status()).toContain('\u5f53\u524d\u7248\u672b\u5c3e');
    expect(notice()?.hidden).toBe(false);
    const links=[...notice()!.querySelectorAll<HTMLAnchorElement>('a')];
    expect(links.map(a=>a.getAttribute('href'))).toEqual(['#read/book/full/opening','#work/book']);
    links[0].click();
    await vi.waitFor(()=>expect(prose()).toContain('BEGINNING'));
    expect(prose()).not.toContain('SAVED FIRST CHAPTER PAGE');
    expect(location.hash).toBe('#read/book/full/opening');

    go('#read/book/single/opening');
    expect(notice()?.hidden).toBe(true);
    next().click();
    expect(prose()).toContain('SAVED FIRST CHAPTER PAGE');
    notice()!.querySelector<HTMLButtonElement>('[data-reader-restart-edition]')!.click();
    expect(prose()).toContain('BEGINNING');
    expect(document.activeElement?.getAttribute('data-paragraph')).toBe('1');
    expect(notice()?.hidden).toBe(true);
    expect(location.hash).toBe('#read/book/single/opening');
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(scroll)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',scroll);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
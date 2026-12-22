// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('retains exact offset through width, font and line spacing repagination of a long heading',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const stored='abf-reader-preferences-v1';
  const prior=localStorage.getItem(stored);
  localStorage.setItem(stored,JSON.stringify({theme:'system',font:19,line:1.8}));
  const anchorMarker='[ONLY SAVED OFFSET]';
  const long='a'.repeat(410)+anchorMarker+'z'.repeat(1000);
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'work',title:'Fixture',author:'author',editions:[
    {id:'full',label:'Full',format:'web',sample:false,chapters:[{id:'one',title:'Heading fixture',paragraphs:[long,'Final body'],heading_levels:{1:2}}]},
  ]}]};
  history.replaceState(null,'','#read/work/full/one');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(raw))));
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(()=>expect(document.querySelector('.prose h2')).not.toBeNull());
    const select=document.querySelector<HTMLSelectElement>('.pager select')!;
    select.value='compact';select.dispatchEvent(new Event('change'));
    document.querySelectorAll<HTMLButtonElement>('.pager button')[1].click();
    const fragment=()=>document.querySelector('.prose [data-paragraph="1"]')!;
    expect(fragment().tagName).toBe('P');
    const saved=fragment().textContent;
    expect(saved?.startsWith(anchorMarker)).toBe(true);
    const width=document.querySelector<HTMLSelectElement>('#reader-width')!;
    const font=document.querySelector<HTMLInputElement>('#font')!;
    const line=document.querySelector<HTMLInputElement>('#line')!;
    expect(width.value).toBe('standard');
    const choose=(control:HTMLSelectElement|HTMLInputElement,value:string)=>{
      control.value=value;control.dispatchEvent(new Event('input'));
    };
    choose(width,'narrow');
    expect(document.documentElement.dataset.readerWidth).toBe('narrow');
    expect(fragment().textContent).toContain(anchorMarker);
    expect(fragment().textContent).not.toBe(saved);
    choose(font,'28');choose(line,'2.4');
    expect(fragment().textContent).toContain(anchorMarker);
    expect(JSON.parse(localStorage.getItem(stored)!)).toMatchObject({width:'narrow',font:28,line:2.4});
    choose(width,'standard');choose(font,'19');choose(line,'1.8');
    expect(fragment().textContent).toBe(saved);
    expect(Object.prototype.hasOwnProperty.call(JSON.parse(localStorage.getItem(stored)!),'width')).toBe(false);
    expect(location.hash).toBe('#read/work/full/one');
  }finally{
    if(prior===null)localStorage.removeItem(stored);else localStorage.setItem(stored,prior);
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});

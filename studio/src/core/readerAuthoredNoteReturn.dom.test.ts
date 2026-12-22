// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect,it,vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('returns from the opened author note to its exact final source fragment without changing page or reopening',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const source='Long source text '.repeat(73)+'EXACT SOURCE END';
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'full',label:'Full',format:'web',sample:false,chapters:[{
      id:'one',title:'Opening',paragraphs:['Before',source,'After'],
      public_translation:{paragraph:2,language:'ar',direction:'rtl',text:'Public translated explanation'},
      annotations:[{id:'one-note',paragraph:2,label:'First note',text:'First authored note'},
        {id:'two-note',paragraph:2,label:'Second note',text:'Second authored note'}],
    }]},
  ]}]};
  history.replaceState(null,'','#read/book/full/one');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(raw))));
  const old=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const prose=()=>document.querySelector('.prose')!;
    await vi.waitFor(()=>expect(prose()).not.toBeNull());
    const mode=document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value='compact';mode.dispatchEvent(new Event('change'));
    const notes=()=>prose().querySelectorAll<HTMLDetailsElement>('.authored-note');
    expect(notes()).toHaveLength(0);
    const buttons=document.querySelectorAll<HTMLButtonElement>('.pager button');
    let turns=0;
    while(!notes().length&&turns<8){buttons[1].click();turns++;}
    expect(turns).toBeGreaterThan(1);
    const exact=prose().querySelector<HTMLElement>('[data-paragraph="2"]')!;
    expect(exact.textContent?.endsWith('EXACT SOURCE END')).toBe(true);
    expect(exact.textContent).not.toBe(source);
    const [first,second]=notes();
    expect(first.previousElementSibling?.className).toBe('reader-public-translation');
    expect(second.previousElementSibling).toBe(first);
    second.open=true;
    const back=second.querySelector<HTMLButtonElement>('[data-authored-note-return="2"]')!;
    back.click();
    expect(document.activeElement).toBe(exact);
    expect(second.open).toBe(true);
    expect(notes()[1]).toBe(second);
    expect(prose().querySelector('[data-paragraph="2"]')).toBe(exact);
    expect(location.hash).toBe('#read/book/full/one');
    buttons[0].focus();
    buttons[0].click();
    expect(second.isConnected).toBe(false);
    back.click();
    expect(document.activeElement).toBe(buttons[0]);
  }finally{
    if(old)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',old);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});

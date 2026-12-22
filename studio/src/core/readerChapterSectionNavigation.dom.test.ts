// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('focuses exact duplicate and long heading ordinals, then Escape returns to the invoking outline button',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{
    id:'work',title:'Fixture',author:'author',editions:[{id:'full',label:'Full',format:'web',sample:false,chapters:[
      {id:'one',title:'Current',paragraphs:['Repeated heading','First paragraph. '.repeat(72),'Repeated heading','Long heading '.repeat(95),'Final body'],
        heading_levels:{1:2,3:3,4:2}},
      {id:'other',title:'Other chapter',paragraphs:['OUTSIDE HEADING'],heading_levels:{1:2}},
    ]}],
  }]};
  history.replaceState(null,'','#read/work/full/one');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(raw))));
  const old=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const details=()=>document.querySelector<HTMLDetailsElement>('[data-reader-chapter-sections]');
    await vi.waitFor(()=>expect(details()).not.toBeNull());
    details()!.open=true;
    expect(details()!.textContent).not.toContain('OUTSIDE HEADING');
    const modes=document.querySelector<HTMLSelectElement>('.pager select')!;
    modes.value='compact';modes.dispatchEvent(new Event('change'));
    const button=(ordinal:number)=>details()!.querySelector<HTMLButtonElement>(`[data-section-paragraph="${ordinal}"]`)!;
    expect(button(1).textContent).toBe(button(3).textContent);
    button(3).click();
    expect(document.activeElement?.tagName).toBe('H3');
    expect(document.activeElement?.getAttribute('data-paragraph')).toBe('3');
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));
    expect(document.activeElement).toBe(button(3));
    expect(button(4).textContent?.endsWith('…')).toBe(true);
    button(4).click();
    expect(document.activeElement?.tagName).toBe('H2');
    expect(document.activeElement?.getAttribute('data-paragraph')).toBe('4');
    expect(document.activeElement?.textContent?.startsWith('Long heading')).toBe(true);
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));
    expect(document.activeElement).toBe(button(4));
    expect(location.hash).toBe('#read/work/full/one');
  }finally{
    if(old)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',old);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});

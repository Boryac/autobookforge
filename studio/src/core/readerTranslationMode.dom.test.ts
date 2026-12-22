// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('hides only exact companion translations without changing the source fragment, pager, or preferences',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const preferences='abf-reader-preferences-v1';
  const prior=localStorage.getItem(preferences);
  localStorage.setItem(preferences,JSON.stringify({theme:'system',font:19,line:1.8}));
  const original='a'.repeat(410)+'[EXACT OFFSET]'+ 'z'.repeat(700);
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'work',title:'Fixture',author:'author',editions:[
    {id:'full',label:'Full',format:'web',sample:false,chapters:[
      {id:'one',title:'Paired',language:'he',direction:'rtl',paragraphs:[original,'Unpaired source'],heading_levels:{1:2},
       public_translation:{paragraph:1,language:'ar',direction:'rtl',text:'Approved translation'}},
      {id:'two',title:'Unpaired',paragraphs:['Other chapter']},
    ]},
  ]}]};
  history.replaceState(null,'','#read/work/full/one');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(raw))));
  const priorScroll=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  const intoView=vi.fn();
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:intoView});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const select=()=>document.querySelector<HTMLSelectElement>('.pager select')!;
    const toggle=()=>document.querySelector<HTMLButtonElement>('[data-reader-translation-toggle]')!;
    const translation=()=>document.querySelector<HTMLElement>('.prose .reader-public-translation')!;
    const source=()=>document.querySelector('.prose [data-paragraph="1"]')!;
    await vi.waitFor(()=>expect(toggle()).toBeTruthy());
    const settings=localStorage.getItem(preferences);
    expect(document.querySelector('.prose')?.getAttribute('lang')).toBe('he');
    expect(document.querySelector('.prose')?.getAttribute('dir')).toBe('rtl');
    expect(translation().getAttribute('lang')).toBe('zh-CN');
    expect(translation().querySelector('p')?.getAttribute('lang')).toBe('ar');
    expect(translation().querySelector('p')?.getAttribute('dir')).toBe('rtl');
    expect(toggle().getAttribute('aria-pressed')).toBe('true');
    expect(translation().hidden).toBe(false);
    const continuousSource=source();
    toggle().click();
    expect(toggle().getAttribute('aria-pressed')).toBe('false');
    expect(translation().hidden).toBe(true);
    expect(source()).toBe(continuousSource);
    expect(source().textContent).toBe(original);
    expect(document.querySelectorAll('.prose .reader-public-translation')).toHaveLength(1);
    select().value='compact';select().dispatchEvent(new Event('change'));
    const next=document.querySelectorAll<HTMLButtonElement>('.pager .link-row button')[1];
    next.click();
    expect(source().textContent).toContain('[EXACT OFFSET]');
    for(let i=0;i<6&&!translation();i++)next.click();
    expect(translation()?.hidden).toBe(true);
    const exactFragment=source(), position=document.querySelector<HTMLOutputElement>('.pager output')?.value;
    expect(exactFragment.tagName).toBe('P');
    toggle().focus();toggle().click();
    expect(translation().hidden).toBe(false);
    expect(source()).toBe(exactFragment);
    expect(document.querySelector<HTMLOutputElement>('.pager output')?.value).toBe(position);
    expect(document.activeElement).toBe(toggle());
    expect(localStorage.getItem(preferences)).toBe(settings);
    const previous=document.querySelector<HTMLButtonElement>('.pager .link-row button')!;
    for(let i=0;i<6&&previous.getAttribute('aria-disabled')!=='true';i++)previous.click();
    expect(source().tagName).toBe('H2');
    expect(translation()).toBeNull();
    toggle().click();
    expect(toggle().getAttribute('aria-pressed')).toBe('false');
    const directory=document.querySelector<HTMLDetailsElement>('[data-reader-translation-directory]')!;
    const entries=[...directory.querySelectorAll<HTMLButtonElement>('ol button')];
    expect(entries.map(entry=>entry.getAttribute('data-reader-translation-jump'))).toEqual(['1']);
    directory.open=true;
    entries[0].click();
    expect(source().tagName).toBe('P');
    expect(translation().getAttribute('data-reader-translation')).toBe('1');
    expect(translation().previousElementSibling).toBe(source());
    expect(translation().hidden).toBe(false);
    expect(document.activeElement).toBe(translation());
    expect(intoView.mock.contexts[intoView.mock.contexts.length - 1]).toBe(translation());
    const back=translation().querySelector<HTMLButtonElement>('[data-reader-translation-return="1"]')!;
    const finalFragment=source();
    const pagedPosition=document.querySelector<HTMLOutputElement>('.pager output')?.value;
    back.focus();back.click();
    expect(document.activeElement).toBe(finalFragment);
    expect(intoView.mock.contexts[intoView.mock.contexts.length - 1]).toBe(finalFragment);
    expect(source()).toBe(finalFragment);
    expect(document.querySelector<HTMLOutputElement>('.pager output')?.value).toBe(pagedPosition);
    expect(translation().hidden).toBe(false);
    toggle().focus();toggle().click();
    back.click();expect(document.activeElement).toBe(toggle());
    toggle().click();
    expect(toggle().getAttribute('aria-pressed')).toBe('true');
    expect(location.hash).toBe('#read/work/full/one');
    expect(localStorage.getItem(preferences)).toBe(settings);
    const stale=toggle();
    location.hash='#read/work/full/two';
    window.dispatchEvent(new HashChangeEvent('hashchange'));
    await vi.waitFor(()=>expect(document.querySelector('.prose')?.textContent).toContain('Other chapter'));
    stale.click();
    back.click();expect(document.activeElement).not.toBe(finalFragment);
    expect(toggle()).toBeNull();
    expect(translation()).toBeNull();
  }finally{
    if(prior===null)localStorage.removeItem(preferences);else localStorage.setItem(preferences,prior);
    if(priorScroll)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',priorScroll);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
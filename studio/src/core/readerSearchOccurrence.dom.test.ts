// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('labels repeated matches distinctly, associates individual excerpts, and focuses the exact occurrence',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const repeated='EARLY needle FIRST CONTEXT '+ 'filler '.repeat(122)+'LATER needle SECOND CONTEXT';
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'sample',label:'Trial',format:'web',sample:true,chapters:[
      {id:'one',title:'Chapter',paragraphs:[repeated]},
      {id:'two',title:'Next chapter',paragraphs:['CROSS needle THIRD CONTEXT']},
    ]},
    {id:'full',label:'Full',format:'web',sample:false,chapters:[{id:'other',title:'Private chapter',paragraphs:['HIDDEN needle']}]},
  ]}]};
  history.replaceState(null,'','#read/book/sample/one');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(raw)));
  vi.stubGlobal('fetch',fetcher);
  const scroll=vi.fn();
  const descriptor=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:scroll});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const query=()=>document.querySelector<HTMLInputElement>('#edition-search')!;
    await vi.waitFor(()=>expect(query()).not.toBeNull());
    const mode=document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value='compact';mode.dispatchEvent(new Event('change'));
    const panel=query().closest('details')!;
    panel.open=true;query().value='needle';
    query().form!.dispatchEvent(new SubmitEvent('submit',{cancelable:true}));
    const results=[...panel.querySelectorAll<HTMLButtonElement>('ol button')];
    expect(results).toHaveLength(3);
    expect(results[0].textContent).toMatch(/\u7b2c 1 \u5904\u5339\u914d$/);
    expect(results[1].textContent).toMatch(/\u7b2c 2 \u5904\u5339\u914d$/);
    const snippets=results.map(button=>document.getElementById(button.getAttribute('aria-describedby')!)!);
    expect(snippets[0]).not.toBe(snippets[1]);
    expect(snippets[0].textContent).toContain('FIRST CONTEXT');
    expect(snippets[1].textContent).toContain('SECOND CONTEXT');
    expect(panel.textContent).not.toContain('HIDDEN');
    expect(snippets.every(node=>node.querySelector('mark')?.textContent==='needle')).toBe(true);
    const mark=()=>document.querySelector('.prose mark')!;
    results[1].focus();results[1].click();
    expect(mark().textContent).toBe('needle');
    expect(mark().parentElement?.textContent).toContain('SECOND CONTEXT');
    expect(mark().parentElement?.textContent).not.toContain('FIRST CONTEXT');
    expect(document.activeElement).toBe(mark().parentElement);
    expect(scroll.mock.contexts[scroll.mock.contexts.length - 1]).toBe(document.activeElement);
    const position=()=>document.querySelector<HTMLOutputElement>('.pager output')!.value;
    const secondPage=position();
    results[0].focus();results[0].click();
    expect(mark().parentElement?.textContent).toContain('FIRST CONTEXT');
    expect(mark().parentElement?.textContent).not.toContain('SECOND CONTEXT');
    expect(position()).not.toBe(secondPage);
    expect(document.activeElement).toBe(mark().parentElement);
    const back=()=>document.querySelector<HTMLButtonElement>('[data-reader-return-search-result]')!;
    expect(back().hidden).toBe(false);
    back().click();
    expect(document.activeElement).toBe(results[0]);
    expect(back().hidden).toBe(true);
    results[2].focus();results[2].click();
    await vi.waitFor(()=>expect(location.hash).toBe('#read/book/sample/two'));
    await vi.waitFor(()=>expect(document.activeElement?.textContent).toContain('THIRD CONTEXT'));
    expect(back().hidden).toBe(false);
    expect(location.href).not.toContain('needle');
    back().click();
    await vi.waitFor(()=>expect(location.hash).toBe('#read/book/sample/one'));
    await vi.waitFor(()=>expect(query().closest('details')?.open).toBe(true));
    const restored=query().closest('details')!;
    const reopened=[...restored.querySelectorAll<HTMLButtonElement>('ol button')];
    expect(restored.open).toBe(true);
    expect(query().value).toBe('needle');
    expect(reopened).toHaveLength(3);
    expect(document.activeElement).toBe(reopened[2]);
    expect(back().hidden).toBe(true);
    reopened[0].click();
    expect(back().hidden).toBe(false);
    query().value='FIRST CONTEXT';
    query().form!.dispatchEvent(new SubmitEvent('submit',{cancelable:true}));
    expect(back().hidden).toBe(true);
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(descriptor)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',descriptor);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
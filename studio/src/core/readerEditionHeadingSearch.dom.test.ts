// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('finds only authored headings of the current trial edition and jumps to their first exact fragment',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'sample',label:'Trial edition',format:'web',sample:true,chapters:[
      {id:'one',title:'Opening',paragraphs:['needle in prose','needle first heading'],heading_levels:{2:2}},
      {id:'two',title:'Following',paragraphs:['needle in following prose','a'.repeat(697)+' needle needle FINAL TOKEN'],heading_levels:{2:3}},
    ]},
    {id:'full',label:'Full edition',format:'web',sample:false,chapters:[
      {id:'unreleased',title:'Not in the trial',paragraphs:['needle FULL ONLY'],heading_levels:{1:2}},
    ]},
  ]}]};
  history.replaceState(null,'','#read/book/sample/one');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(raw)));
  vi.stubGlobal('fetch',fetcher);
  const descriptor=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const search=()=>document.querySelector<HTMLInputElement>('#edition-search')!;
    await vi.waitFor(()=>expect(search()).not.toBeNull());
    const panel=search().closest('details')!;
    panel.open=true;
    search().value='needle';
    const submit=()=>search().form!.dispatchEvent(new SubmitEvent('submit',{cancelable:true}));
    const hits=()=>[...panel.querySelectorAll<HTMLButtonElement>('ol button')];
    submit();expect(hits()).toHaveLength(5);
    document.querySelector<HTMLInputElement>('#reader-edition-heading-only')!.checked=true;
    submit();expect(hits()).toHaveLength(2);
    expect(panel.textContent).not.toMatch(/needle in prose|needle in following prose|FULL ONLY/);
    hits()[0].click();
    expect(document.activeElement).toBe(document.querySelector('.prose h2[data-paragraph="2"]'));
    const mode=document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value='compact';mode.dispatchEvent(new Event('change'));
    hits()[1].click();
    await vi.waitFor(()=>expect(document.activeElement).toBe(document.querySelector('.prose h3[data-paragraph="2"]')));
    expect(location.hash).toBe('#read/book/sample/two');
    expect(document.activeElement?.textContent).toMatch(/^a+/);
    expect(document.activeElement?.textContent).not.toContain('FINAL TOKEN');
    expect(document.querySelector('.prose mark')).toBeNull();
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(descriptor)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',descriptor);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
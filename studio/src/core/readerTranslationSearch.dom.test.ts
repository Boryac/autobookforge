// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('searches only approved current-edition translations and focuses the exact repeat without marking the original',async()=>{
  const pair=(text:string,language='ar')=>({paragraph:1,language,direction:language==='ar'?'rtl':'ltr',text});
  const raw={version:1,authors:[{id:'author',name:'Writer'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'sample',label:'Trial',format:'web',sample:true,chapters:[
      {id:'one',title:'First',paragraphs:['needle in original only'],heading_levels:{1:2}},
      {id:'two',title:'Second',paragraphs:['LONG ORIGINAL '+ 'x'.repeat(750)+' ORIGINAL LAST'],
        public_translation:pair('EARLY needle FIRST '+ 'context '.repeat(39)+' LATER needle SECOND')},
      {id:'fr',title:'French',paragraphs:['French original'],public_translation:pair('FR BASE needle','FR')},
      {id:'fr-ca',title:'French Canada',paragraphs:['Canadian original'],public_translation:pair('FR CANADA needle','fr-CA')},
    ]},
    {id:'full',label:'Full',format:'web',sample:false,chapters:[
      {id:'unlisted',title:'Unlisted chapter',paragraphs:['OTHER SOURCE'],public_translation:pair('needle FULL ONLY','ja')},
    ]},
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/book/sample/one');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(raw)));
  vi.stubGlobal('fetch',fetcher);
  const descriptor=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const query=()=>document.querySelector<HTMLInputElement>('#edition-search')!;
    await vi.waitFor(()=>expect(query()).toBeTruthy());
    const mode=document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value='compact';mode.dispatchEvent(new Event('change'));
    const panel=()=>query().closest('details')!;
    const searchText=()=>panel().querySelector('ol')?.textContent??'';
    const hits=()=>[...panel().querySelectorAll<HTMLButtonElement>('ol button')];
    panel().open=true;query().value='needle';
    const submit=()=>query().form!.dispatchEvent(new SubmitEvent('submit',{cancelable:true}));
    submit();expect(hits()).toHaveLength(1);
    const checkbox=()=>document.querySelector<HTMLInputElement>('#reader-edition-translation-only')!;
    const heading=document.querySelector<HTMLInputElement>('#reader-edition-heading-only')!;
    const language=()=>document.querySelector<HTMLSelectElement>('#reader-edition-translation-language')!;
    expect(language().disabled).toBe(true);
    expect([...language().options].map(item=>item.value)).toEqual(['','ar','fr','fr-ca']);
    heading.checked=true;heading.dispatchEvent(new Event('change'));
    checkbox().checked=true;checkbox().dispatchEvent(new Event('change'));
    expect(heading.checked).toBe(false);
    expect(language().disabled).toBe(false);
    submit();expect(hits()).toHaveLength(4);
    language().value='fr';submit();expect(hits()).toHaveLength(1);
    expect(searchText()).toContain('FR BASE');
    expect(searchText()).not.toContain('FR CANADA');
    language().value='fr-ca';submit();expect(hits()).toHaveLength(1);
    expect(searchText()).toContain('FR CANADA');
    expect(searchText()).not.toContain('FR BASE');
    language().value='ar';submit();expect(hits()).toHaveLength(2);
    expect(panel().textContent).not.toMatch(/original only|FULL ONLY/);
    const snippet=document.getElementById(hits()[1].getAttribute('aria-describedby')!)!;
    expect(snippet.getAttribute('lang')).toBe('ar');
    expect(snippet.getAttribute('dir')).toBe('rtl');
    expect(snippet.textContent).toContain('SECOND');
    hits()[1].click();
    await vi.waitFor(()=>expect(document.activeElement?.tagName).toBe('MARK'));
    expect(location.hash).toBe('#read/book/sample/two');
    const mark=document.activeElement!;
    expect(mark.textContent).toBe('needle');
    expect(mark.previousSibling?.textContent).toMatch(/LATER $/);
    const translated=mark.closest('.reader-public-translation')!;
    expect(translated.querySelector('p')?.getAttribute('lang')).toBe('ar');
    expect(translated.previousElementSibling?.textContent).toContain('ORIGINAL LAST');
    expect(translated.previousElementSibling?.querySelector('mark')).toBeNull();
    document.querySelector<HTMLButtonElement>('[data-reader-return-search-result]')!.click();
    await vi.waitFor(()=>expect(document.activeElement).toBe(hits()[1]));
    expect(location.hash).toBe('#read/book/sample/one');
    expect(checkbox().checked).toBe(true);
    expect(language().value).toBe('ar');
    expect(language().disabled).toBe(false);
    expect(query().value).toBe('needle');
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(descriptor)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',descriptor);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
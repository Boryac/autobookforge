// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('filters only exact picture or translated chapters in this edition and preserves the active chapter link',async()=>{
  const picture={
    width_px:600,height_px:400,title:'Picture',language:'en',
    illustration:{rect:{x:0,y:0,width:600,height:225},asset_path:'art/cover.png',alt:'Public picture'},
    child:{rect:{x:0,y:225,width:600,height:70},text:'Authored text',font_px:24},cues:{child_ms:500},
  };
  const text=(id:string,value:string)=>({id,title:'Same title',paragraphs:[value]});
  const catalog={version:1,authors:[{id:'author',name:'Writer'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'sample',label:'Trial',format:'web',sample:true,chapters:[
      text('plain','Plain current'),
      {id:'picture',title:'Same title',paragraphs:[],picture_pages:[picture]},
      {...text('translated','Exact translated source'),public_translation:{paragraph:1,language:'en',direction:'ltr',text:'Authored paired translation'}},
    ]},
    {id:'full',label:'Full',format:'web',sample:false,chapters:[
      {...text('other','Unlisted full-only'),picture_pages:[picture]},
    ]},
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/book/sample/plain');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(catalog)));
  vi.stubGlobal('fetch',fetcher);
  const descriptor=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const filter=()=>document.querySelector<HTMLSelectElement>('#reader-chapter-filter')!;
    await vi.waitFor(()=>expect(filter()).toBeTruthy());
    const contents=()=>filter().closest('details')!;
    const rows=()=>[...contents().querySelectorAll<HTMLLIElement>('ol li')];
    const visibles=()=>rows().filter(row=>!row.hidden).map(row=>row.querySelector('a')!.getAttribute('href'));
    contents().open=true;
    expect([...filter().options].map(option=>option.value)).toEqual(['','picture','translation']);
    const all=['#read/book/sample/plain','#read/book/sample/picture','#read/book/sample/translated'];
    expect(visibles()).toEqual(all);
    const choose=(value:string)=>{filter().value=value;filter().dispatchEvent(new Event('change'));};
    choose('picture');expect(visibles()).toEqual([all[1]]);
    choose('translation');expect(visibles()).toEqual([all[2]]);
    expect(rows()[2].value).toBe(3);
    expect(rows()[2].querySelector('a')?.getAttribute('aria-label')).toBe('\u7b2c 3 \u7ae0 Same title');
    expect(contents().querySelector('[role=status]')?.textContent).toContain('1 / 3');
    expect(contents().querySelector('[aria-current=page]')?.getAttribute('href')).toBe(all[0]);
    expect(location.hash).toBe(all[0]);
    document.querySelector<HTMLButtonElement>('#reader-locate-contents')!.click();
    expect(filter().value).toBe('');
    expect(visibles()).toEqual(all);
    expect(document.activeElement?.getAttribute('href')).toBe(all[0]);
    choose('translation');
    const exactTarget=rows().filter(row=>!row.hidden)[0].querySelector<HTMLAnchorElement>('a')!;
    history.replaceState(null,'',exactTarget.getAttribute('href')!);
    window.dispatchEvent(new Event('hashchange'));
    expect(document.querySelector('.prose')?.textContent).toContain('Exact translated source');
    expect(contents().querySelector('[aria-current=page]')?.getAttribute('href')).toBe(all[2]);
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(descriptor)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',descriptor);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
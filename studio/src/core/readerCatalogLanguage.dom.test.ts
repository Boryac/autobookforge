// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('discovers exact declared source languages and links only to actually matching included chapters',async()=>{
  const chapter=(id:string,title:string,language?:string)=>({id,title,paragraphs:['French-looking text'],...(language?{language}:{})});
  const edition=(id:string,sample:boolean,chapters:unknown[])=>({id,label:id,format:'web',sample,chapters});
  const picture={
    width_px:600,height_px:400,title:'Arabic picture',language:'ar',
    illustration:{rect:{x:0,y:0,width:600,height:225},asset_path:'art/plate.png',alt:'Picture description'},
    child:{rect:{x:0,y:225,width:600,height:70},text:'Authored child',font_px:24},cues:{child_ms:500},
  };
  const data={version:1,authors:[{id:'one',name:'Same name'},{id:'two',name:'Same name'},{id:'three',name:'Undeclared'}],
    series:[{id:'series-one',title:'Series One'}],works:[
      {id:'atlas',title:'Atlas',author:'one',series:'series-one',editions:[
        edition('trial',true,[chapter('trial-start','Trial start'),chapter('trial-fr','Trial French','FR')]),
        edition('full',false,[chapter('full-en','Full English','en'),chapter('full-fr','Full French','fr')]),
      ]},
      {id:'translation',title:'Translation only',author:'one',editions:[edition('full',false,[
        {...chapter('translated','Spanish original','es'),public_translation:{paragraph:1,language:'ja',direction:'ltr',text:'Approved Japanese'}},
      ])]},
      {id:'picture',title:'Picture',author:'two',editions:[edition('full',false,[
        {id:'picture-start',title:'Picture chapter',paragraphs:[],picture_pages:[picture]},
      ])]},
      {id:'unknown',title:'Without metadata',author:'three',editions:[edition('full',false,[chapter('unknown-one','Unknown')])]},
    ]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#catalog');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(data)));
  vi.stubGlobal('fetch',fetcher);
  const go=(hash:string)=>{history.replaceState(null,'',hash);window.dispatchEvent(new Event('hashchange'));};
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const selector=()=>document.querySelector<HTMLSelectElement>('#reader-catalog-source-language')!;
    const labels=()=>[...document.querySelectorAll('a.work-title')].map(a=>a.textContent);
    const options=()=>[...selector().options].map(option=>option.value);
    const links=()=>[...document.querySelectorAll<HTMLAnchorElement>('[data-catalog-language-editions] a')];
    const choose=(value:string)=>{selector().value=value;selector().dispatchEvent(new Event('change'));};
    await vi.waitFor(()=>expect(selector()).toBeTruthy());
    expect(options()).toEqual(['','ar','en','es','fr']);
    choose('fr');
    expect(labels()).toEqual(['Atlas']);
    expect(links().map(link=>link.getAttribute('href'))).toEqual([
      '#read/atlas/trial/trial-fr','#read/atlas/full/full-fr',
    ]);
    expect(links()[0].textContent).toContain('\u8bd5\u8bfb');
    expect(links()[1].textContent).toContain('\u5b8c\u6574\u7248');
    const search=document.querySelector<HTMLInputElement>('#catalog-search')!;
    search.value='Picture';search.dispatchEvent(new Event('input'));
    expect(labels()).toEqual([]);
    search.value='';search.dispatchEvent(new Event('input'));
    go(links()[0].getAttribute('href')!);
    expect(document.querySelector('#chapter-heading')?.textContent).toBe('Trial French');
    go('#catalog');expect(selector().value).toBe('fr');
    choose('ar');expect(labels()).toEqual(['Picture']);
    expect(links()[0].getAttribute('href')).toBe('#read/picture/full/picture-start');
    go('#author/one');expect(options()).toEqual(['','en','es','fr']);
    choose('es');expect(labels()).toEqual(['Translation only']);
    go('#series/series-one');expect(options()).toEqual(['','en','fr']);
    go('#author/three');expect(selector()).toBeNull();
    expect(labels()).toEqual(['Without metadata']);
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{vi.unstubAllGlobals();document.body.replaceChildren();}
});
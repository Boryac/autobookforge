// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('previews and saves only public bibliographic metadata for one explicitly selected local edition',async()=>{
  const raw={version:1,authors:[{id:'writer',name:'Writer <name>',bio:'NOT INCLUDED BIO'}],works:[
    {id:'book',title:'Book <literal>',author:'writer',description:'NOT INCLUDED DESCRIPTION',editions:[
      {id:'trial',label:'Reader edition',format:'web',sample:true,isbn:'NOT INCLUDED ISBN',price:'NOT INCLUDED PRICE',chapters:[
        {id:'public',title:'NOT INCLUDED CHAPTER TITLE',language:'FR',paragraphs:['NOT INCLUDED PROSE'],
          public_translation:{paragraph:1,language:'ja',direction:'ltr',text:'NOT INCLUDED TRANSLATION'},
          annotations:[{id:'note',paragraph:1,label:'Note',text:'NOT INCLUDED NOTE'}]},
      ]},
      {id:'full',label:'Reader edition',format:'web',sample:false,chapters:[
        {id:'full',title:'Full chapter',language:'en',paragraphs:['NOT INCLUDED FULL SOURCE']},
      ]},
    ]},
    {id:'other',title:'Different work',author:'writer',editions:[{id:'other',label:'Other edition',format:'web',chapters:[
      {id:'other',title:'Optional language',paragraphs:['Ordinary']},
    ]}]},
  ]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#work/book');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(raw)));
  vi.stubGlobal('fetch',fetcher);
  const blobs:Blob[]=[], downloads:string[]=[];
  const create=Object.getOwnPropertyDescriptor(URL,'createObjectURL'),revoke=Object.getOwnPropertyDescriptor(URL,'revokeObjectURL');
  Object.defineProperty(URL,'createObjectURL',{configurable:true,value:(blob:Blob)=>{blobs.push(blob);return 'blob:bibliography';}});
  Object.defineProperty(URL,'revokeObjectURL',{configurable:true,value:vi.fn()});
  const spy=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){downloads.push(this.download);});
  const read=(blob:Blob)=>new Promise<string>((resolve,reject)=>{
    const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));
    reader.onerror=reject;reader.readAsText(blob);
  });
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const panel=()=>document.querySelector<HTMLDetailsElement>('[data-reader-bibliography]')!;
    await vi.waitFor(()=>expect(panel()).toBeTruthy());
    panel().open=true;
    const select=panel().querySelector<HTMLSelectElement>('select')!;
    const preview=panel().querySelector<HTMLElement>('[data-reader-bibliography-preview]')!;
    const save=panel().querySelector<HTMLButtonElement>('[data-reader-bibliography-save]')!;
    save.click();expect(blobs).toHaveLength(0);
    function choose(id:string){
      select.value=id;select.dispatchEvent(new Event('change'));
    }
    expect([...select.options].map(o=>o.value)).toEqual(['','trial','full']);
    choose('trial');
    expect(preview.hidden).toBe(false);
    expect(preview.textContent).toContain('Writer <name>');
    expect(preview.textContent).toContain('\u8bd5\u8bfb');
    expect(preview.textContent).not.toContain('NOT INCLUDED');
    expect(preview.querySelector('literal')).toBeNull();
    expect(blobs).toHaveLength(0);
    select.value='full';save.click();expect(blobs).toHaveLength(0);
    choose('trial');save.click();
    expect(downloads).toEqual(['book-trial-bibliography.json']);
    const exported=await read(blobs[0]);
    expect(JSON.parse(exported)).toEqual({type:'abf-reader-edition-bibliography',version:1,
      work_id:'book',title:'Book <literal>',author_id:'writer',author:'Writer <name>',edition_id:'trial',
      edition_label:'Reader edition',format:'web',scope:'trial',declared_source_languages:['fr'],
    });
    expect(exported).not.toMatch(/NOT INCLUDED|isbn|price|full|http|other/);
    choose('full');save.click();
    expect(JSON.parse(await read(blobs[1]))).toMatchObject({edition_id:'full',scope:'full',declared_source_languages:['en']});

    history.replaceState(null,'','#work/other');
    save.click();expect(blobs).toHaveLength(2);
    window.dispatchEvent(new Event('hashchange'));
    const other=panel();other.open=true;
    const otherSelect=other.querySelector<HTMLSelectElement>('select')!;
    otherSelect.value='other';otherSelect.dispatchEvent(new Event('change'));
    expect(other.querySelector('dl')?.textContent).toContain('\u672a\u58f0\u660e');
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(create)Object.defineProperty(URL,'createObjectURL',create);else Reflect.deleteProperty(URL,'createObjectURL');
    if(revoke)Object.defineProperty(URL,'revokeObjectURL',revoke);else Reflect.deleteProperty(URL,'revokeObjectURL');
    spy.mockRestore();vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
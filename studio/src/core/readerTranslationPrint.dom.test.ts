// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('requires an explicit portable print scope and includes approved translations only in the chosen output',async()=>{
  const pair=(text:string)=>({paragraph:1,language:'ar',direction:'rtl',text});
  const catalog={version:1,authors:[{id:'author',name:'Writer'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'trial',label:'Local trial',format:'web',sample:true,chapters:[
      {id:'one',title:'Translated sample',language:'en',direction:'ltr',paragraphs:['ORIGINAL PAIRED','ORIGINAL UNPAIRED'],
        public_translation:pair('APPROVED <translated>'),annotations:[{id:'note',paragraph:1,text:'AUTHORED NOTE',label:'A note'}]},
      {id:'two',title:'No translations',paragraphs:['OTHER CURRENT CHAPTER']},
    ]},
    {id:'full',label:'Separate full edition',format:'web',sample:false,chapters:[
      {id:'full',title:'Not in trial',paragraphs:['FULL EDITION SOURCE'],public_translation:pair('FULL EDITION TRANSLATION')},
    ]},
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const start='#read/book/trial/one';
  history.replaceState(null,'',start);
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(catalog)));
  vi.stubGlobal('fetch',fetcher);
  const create=Object.getOwnPropertyDescriptor(URL,'createObjectURL'),revoke=Object.getOwnPropertyDescriptor(URL,'revokeObjectURL');
  const blobs:Blob[]=[], filenames:string[]=[];
  Object.defineProperty(URL,'createObjectURL',{configurable:true,value:(blob:Blob)=>{blobs.push(blob);return 'blob:reader-print-locale';}});
  Object.defineProperty(URL,'revokeObjectURL',{configurable:true,value:vi.fn()});
  const save=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){filenames.push(this.download);});
  const read=(blob:Blob)=>new Promise<string>((resolve,reject)=>{
    const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));
    reader.onerror=reject;reader.readAsText(blob);
  });
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const select=()=>document.querySelector<HTMLSelectElement>('#reader-print-language-scope')!;
    const a5=()=>document.querySelector<HTMLButtonElement>('#reader-print-a5')!;
    const regular=()=>document.querySelector<HTMLButtonElement>('#reader-print-text')!;
    await vi.waitFor(()=>expect(select()).toBeTruthy());
    expect(a5().disabled).toBe(true);expect(regular().disabled).toBe(true);
    a5().click();expect(blobs).toHaveLength(0);
    const choose=(scope:string)=>{select().value=scope;select().dispatchEvent(new Event('change'));};
    choose('source-only');
    expect(a5().disabled).toBe(false);
    a5().click();
    const source=await read(blobs[0]);
    const sourceDocument=new DOMParser().parseFromString(source,'text/html');
    expect(sourceDocument.querySelector('.translation-scope')?.textContent).toContain('\u539f\u6587\u7248');
    expect(source).toContain('size:148mm 210mm');
    expect(source).toContain('ORIGINAL PAIRED');
    expect(source).toContain('ORIGINAL UNPAIRED');
    expect(source).toContain('AUTHORED NOTE');
    expect(source).not.toMatch(/APPROVED|FULL EDITION|OTHER CURRENT CHAPTER/);
    select().value='with-approved';regular().click();
    expect(blobs).toHaveLength(1);
    document.querySelector<HTMLButtonElement>('[data-reader-translation-toggle]')!.click();
    expect(document.querySelector<HTMLElement>('.reader-public-translation')?.hidden).toBe(true);
    choose('with-approved');regular().click();
    const bilingual=await read(blobs[1]);
    const bilingualDocument=new DOMParser().parseFromString(bilingual,'text/html');
    const translated=bilingualDocument.querySelector('aside[lang="zh-CN"] p')!;
    expect(translated.textContent).toBe('APPROVED <translated>');
    expect(translated.getAttribute('lang')).toBe('ar');
    expect(translated.getAttribute('dir')).toBe('rtl');
    expect(translated.querySelector('translated')).toBeNull();
    expect(bilingualDocument.querySelector('.translation-scope')?.textContent).toContain('\u672a\u914d\u5bf9\u6bb5\u843d');
    expect(bilingual).toContain('ORIGINAL UNPAIRED');
    expect(bilingual).not.toMatch(/FULL EDITION|OTHER CURRENT CHAPTER/);
    expect(filenames).toEqual(['book-trial-one-source-print-a5.html','book-trial-one-bilingual-print.html']);
    const stale=regular();
    history.replaceState(null,'','#read/book/trial/two');
    stale.click();expect(blobs).toHaveLength(2);
    window.dispatchEvent(new Event('hashchange'));
    expect(select()).toBeNull();expect(regular().disabled).toBe(false);
    regular().click();
    expect(filenames[2]).toBe('book-trial-two-print.html');
    expect((await read(blobs[2]))).not.toContain('translation-scope');
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(create)Object.defineProperty(URL,'createObjectURL',create);else Reflect.deleteProperty(URL,'createObjectURL');
    if(revoke)Object.defineProperty(URL,'revokeObjectURL',revoke);else Reflect.deleteProperty(URL,'revokeObjectURL');
    save.mockRestore();vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
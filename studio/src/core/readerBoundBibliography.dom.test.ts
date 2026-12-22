// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Node APIs only used by this fixture.
import {createHash,webcrypto} from 'node:crypto';
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('verifies an exported bibliography against actual loaded full-edition bytes without opening a work automatically',async()=>{
  const raw=JSON.stringify({version:1,authors:[{id:'writer',name:'Literal <author>'}],works:[
    {id:'book',title:'Exact <book>',author:'writer',editions:[{id:'full',label:'Full reader edition',format:'web',sample:false,chapters:[
      {id:'opening',title:'Do not copy chapter',language:'en',paragraphs:['DO NOT COPY SOURCE']},
    ]}]},
  ]});
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#work/book');
  const digest=createHash('sha256').update(raw).digest('hex');
  const marker=document.createElement('meta');
  marker.name='abf-reader-catalog-sha256';marker.content=digest;
  document.head.append(marker);
  const fetcher=vi.fn(async()=>new Response(raw));
  vi.stubGlobal('fetch',fetcher);vi.stubGlobal('crypto',webcrypto);
  const blobs:Blob[]=[];
  const create=Object.getOwnPropertyDescriptor(URL,'createObjectURL'),revoke=Object.getOwnPropertyDescriptor(URL,'revokeObjectURL');
  Object.defineProperty(URL,'createObjectURL',{configurable:true,value:(blob:Blob)=>{blobs.push(blob);return 'blob:bound-bibliography';}});
  Object.defineProperty(URL,'revokeObjectURL',{configurable:true,value:vi.fn()});
  const simulateSave=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const panel=()=>document.querySelector<HTMLDetailsElement>('[data-reader-bibliography]')!;
    await vi.waitFor(()=>expect(panel()).toBeTruthy());
    panel().open=true;
    const select=panel().querySelector<HTMLSelectElement>('select')!;
    select.value='full';select.dispatchEvent(new Event('change'));
    expect(panel().querySelector('dl')?.textContent).toContain(digest);
    expect(blobs).toHaveLength(0);
    panel().querySelector<HTMLButtonElement>('[data-reader-bibliography-save]')!.click();
    const exported=await new Promise<string>((resolve,reject)=>{
      const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));
      reader.onerror=reject;reader.readAsText(blobs[0]);
    });
    const card=JSON.parse(exported);
    expect(card).toMatchObject({work_id:'book',author_id:'writer',edition_id:'full',scope:'full',catalog_sha256:digest});
    expect(exported).not.toContain('DO NOT COPY');
    const verify=panel().querySelector<HTMLDetailsElement>('[data-reader-bibliography-verify]')!;
    verify.open=true;
    const chooser=verify.querySelector<HTMLInputElement>('input')!;
    const action=()=>verify.querySelector<HTMLAnchorElement>('a');
    function load(value:string,body?:Promise<ArrayBuffer>){
      const bytes=new TextEncoder().encode(value);
      Object.defineProperty(chooser,'files',{configurable:true,value:[{
        size:bytes.length,arrayBuffer:()=>body??Promise.resolve(bytes.buffer),
      }]});
      chooser.dispatchEvent(new Event('change'));
    }
    let release!:(buffer:ArrayBuffer)=>void;
    load(exported,new Promise(resolve=>{release=resolve;}));
    const mismatched=[
      {...card,catalog_sha256:'0'.repeat(64)},{...card,scope:'trial'},{...card,title:'Changed title'},
      {...card,author_id:'somebody-else'},{...card,declared_source_languages:['fr']},
      {...card,isbn:'made-up'},{...card,catalog_sha256:undefined},
    ].map(item=>JSON.stringify(item));
    mismatched.push('{"title":"Ambiguous",'+exported.slice(1));
    for(const invalid of mismatched){
      load(invalid);
      await vi.waitFor(()=>expect(verify.querySelector('[role=status]')?.textContent).toMatch(/\u65e0\u6548/));
      expect(action()).toBeNull();
    }
    release(new TextEncoder().encode(exported).buffer);
    await Promise.resolve();
    expect(action()).toBeNull();
    load(exported);
    await vi.waitFor(()=>expect(action()?.getAttribute('href')).toBe('#read/book/full/opening'));
    expect(location.hash).toBe('#work/book');
    expect(fetcher).toHaveBeenCalledTimes(1);
    load(mismatched[0]);expect(action()).toBeNull();
  }finally{
    if(create)Object.defineProperty(URL,'createObjectURL',create);else Reflect.deleteProperty(URL,'createObjectURL');
    if(revoke)Object.defineProperty(URL,'revokeObjectURL',revoke);else Reflect.deleteProperty(URL,'revokeObjectURL');
    simulateSave.mockRestore();marker.remove();vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
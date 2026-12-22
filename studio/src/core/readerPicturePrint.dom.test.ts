// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('exports the actual picture-only chapter as self-contained A5 text with exact authored words',async()=>{
  const picture=(title:string,alt:string)=>({
    width_px:600,height_px:400,title,language:'en',
    illustration:{rect:{x:0,y:0,width:600,height:225},asset_path:'art/private-filename.png',alt,decorative:!alt},
    child:{rect:{x:0,y:225,width:600,height:70},text:'Child '+title,font_px:24},
    parent:{rect:{x:0,y:295,width:600,height:105},text:'Parent '+title,font_px:20},
    cues:{child_ms:500,parent_ms:1800},
  });
  const chapters=[
    {id:'picture',title:'Picture sequence',paragraphs:[],picture_pages:[picture('Plate <1>','Authored <literal> description'),picture('Decorative','')]},
    {id:'mixed',title:'Mixed chapter',paragraphs:['Original prose'],picture_pages:[picture('Mixed scene','Original scene')]},
  ];
  const catalog={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',author:'author',title:'Fixture',editions:[
    {id:'sample',label:'Trial',format:'web',sample:true,chapters},
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/book/sample/picture');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(catalog)));
  vi.stubGlobal('fetch',fetcher);
  const blobs:Blob[]=[], names:string[]=[];
  const created=Object.getOwnPropertyDescriptor(URL,'createObjectURL'),revoked=Object.getOwnPropertyDescriptor(URL,'revokeObjectURL');
  Object.defineProperty(URL,'createObjectURL',{configurable:true,value:(blob:Blob)=>{blobs.push(blob);return 'blob:picture-print';}});
  Object.defineProperty(URL,'revokeObjectURL',{configurable:true,value:vi.fn()});
  const spy=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){names.push(this.download);});
  const read=(blob:Blob)=>new Promise<string>((resolve,reject)=>{
    const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));
    reader.onerror=reject;reader.readAsText(blob);
  });
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const print=()=>document.querySelector<HTMLButtonElement>('#reader-print-a5')!;
    await vi.waitFor(()=>expect(print()).toBeTruthy());
    expect(blobs).toHaveLength(0);
    expect(document.querySelector('.picture-preview img')).toBeNull();
    print().click();
    expect(names).toEqual(['book-sample-picture-print-a5.html']);
    const html=await read(blobs[0]);
    const doc=new DOMParser().parseFromString(html,'text/html');
    expect(html).toContain('size:148mm 210mm');
    expect(doc.querySelector('.sample')).not.toBeNull();
    const sections=[...doc.querySelectorAll('main > section')];
    expect(sections.map(section=>section.getAttribute('lang'))).toEqual(['en','en']);
    expect(sections[0].querySelector('h2')?.textContent).toBe('Plate <1>');
    expect(sections[0].querySelector('span')?.textContent).toBe('Authored <literal> description');
    expect([...sections[0].querySelectorAll('p')].slice(1).map(node=>node.textContent)).toEqual(['Child Plate <1>','Parent Plate <1>']);
    expect(sections[1].querySelector('strong')).toBeNull();
    expect(doc.querySelector('img,script,literal')).toBeNull();
    expect(html).not.toContain('private-filename.png');
    expect(html).not.toContain('Original prose');

    history.replaceState(null,'','#read/book/sample/mixed');
    window.dispatchEvent(new Event('hashchange'));
    print().click();
    const mixed=new DOMParser().parseFromString(await read(blobs[1]),'text/html');
    expect(mixed.querySelector('main > p')?.textContent).toBe('Original prose');
    expect(mixed.querySelector('main > p + section h2')?.textContent).toBe('Mixed scene');
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(created)Object.defineProperty(URL,'createObjectURL',created);else Reflect.deleteProperty(URL,'createObjectURL');
    if(revoked)Object.defineProperty(URL,'revokeObjectURL',revoked);else Reflect.deleteProperty(URL,'revokeObjectURL');
    spy.mockRestore();vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
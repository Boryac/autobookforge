// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('finds only authored picture text in this edition and opens the exact static occurrence without opening the timeline',async()=>{
  const picture=(title:string,alt:string,child:string,parent:string)=>({
    title,width_px:600,height_px:400,language:'ar',
    illustration:{rect:{x:0,y:0,width:600,height:225},asset_path:'art/plate.png',alt},
    child:{rect:{x:0,y:225,width:600,height:70},text:child,font_px:24},
    parent:{rect:{x:0,y:295,width:600,height:105},text:parent,font_px:20},
    cues:{child_ms:500,parent_ms:1800},
  });
  const family='\u{1f469}\u200d\u{1f469}\u200d\u{1f467}\u200d\u{1f466}';
  const skinTone='\u{1f44d}\u{1f3fd}';
  const catalog={version:1,authors:[{id:'author',name:'Writer'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'trial',label:'Trial',format:'web',sample:true,chapters:[
      {id:'first',title:'Opening',paragraphs:['needle ordinary prose']},
      {id:'picture',title:'Picture chapter',paragraphs:[],picture_pages:[
        picture('First title',family+'x'.repeat(28)+'needle image description'+'y'.repeat(12)+skinTone+' tail','First child','First parent'),
        picture('Second needle title','Second description','EARLY needle first child then LATER needle second child','Second parent'),
      ]},
    ]},
    {id:'full',label:'Full',format:'web',sample:false,chapters:[
      {id:'other',title:'Unlisted',paragraphs:[],picture_pages:[picture('FULL ONLY needle','Full illustration','Full child','Full parent')]},
    ]},
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/book/trial/first');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(catalog)));
  vi.stubGlobal('fetch',fetcher);
  const scroll=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const query=()=>document.querySelector<HTMLInputElement>('#edition-search')!;
    await vi.waitFor(()=>expect(query()).toBeTruthy());
    const search=()=>query().closest('details')!;
    const hits=()=>[...search().querySelectorAll<HTMLButtonElement>('ol button')];
    const pictureMode=()=>document.querySelector<HTMLInputElement>('#reader-edition-picture-only')!;
    search().open=true;query().value='needle';
    const submit=()=>query().form!.dispatchEvent(new SubmitEvent('submit',{cancelable:true}));
    submit();expect(hits()).toHaveLength(1);
    pictureMode().checked=true;pictureMode().dispatchEvent(new Event('change'));
    submit();expect(hits()).toHaveLength(4);
    expect(search().textContent).not.toMatch(/FULL ONLY|ordinary prose/);
    const description=document.getElementById(hits()[0].getAttribute('aria-describedby')!)!;
    expect(description.textContent).toContain('image description');
    expect(description.textContent?.startsWith(family)).toBe(true);
    expect(description.getAttribute('lang')).toBe('ar');
    expect(description.getAttribute('dir')).toBe('auto');
    hits()[3].click();
    await vi.waitFor(()=>expect(document.activeElement?.tagName).toBe('MARK'));
    expect(location.hash).toBe('#read/book/trial/picture');
    const mark=document.activeElement!;
    expect(mark.textContent).toBe('needle');
    expect(mark.previousSibling?.textContent).toMatch(/LATER $/);
    expect(mark.closest('[data-reader-picture-page]')?.getAttribute('data-reader-picture-page')).toBe('2');
    expect(mark.closest('[data-reader-picture-field]')?.getAttribute('data-reader-picture-field')).toBe('child');
    expect(mark.closest('details')?.open).toBe(true);
    expect(document.querySelector('.picture-preview details.contents[open]')).toBeNull();
    expect(document.querySelector('.picture-preview img')).toBeNull();
    document.querySelector<HTMLButtonElement>('[data-reader-return-search-result]')!.click();
    await vi.waitFor(()=>expect(document.activeElement).toBe(hits()[3]));
    expect(location.hash).toBe('#read/book/trial/first');
    expect(pictureMode().checked).toBe(true);
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(scroll)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',scroll);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
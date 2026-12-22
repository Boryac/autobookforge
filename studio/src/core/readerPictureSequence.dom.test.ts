// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('steps only to the exact adjacent authored page without loading or playing it, and focuses its heading',async()=>{
  const picture=(page:number)=>({
    width_px:600,height_px:400,title:page===2?'\u0644\u0648\u062d\u0629 2':'Plate '+page,language:page===2?'ar':'en',
    illustration:{rect:{x:0,y:0,width:600,height:225},asset_path:'art/plate-'+page+'.png',alt:page===3?'':'Exact alt '+page,decorative:page===3},
    child:{rect:{x:0,y:225,width:600,height:70},text:'Authored child '+page,font_px:24},
    parent:{rect:{x:0,y:295,width:600,height:105},text:'Authored parent '+page,font_px:20},
    cues:{child_ms:500,parent_ms:1800},
  });
  const catalog={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',author:'author',title:'Fixture',editions:[
    {id:'edition',label:'Edition',format:'web',chapters:[
      {id:'picture',title:'Picture sequence',paragraphs:[],picture_pages:[1,2,3].map(picture)},
      {id:'other',title:'Another chapter',paragraphs:['Other chapter body']},
    ]},
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/book/edition/picture');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(catalog))));
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const heading=(n:number)=>document.querySelector<HTMLElement>('#picture-page-heading-'+n)!;
    const preview=(n:number)=>heading(n).closest('section')!;
    const timeline=(n:number)=>preview(n).querySelector<HTMLDetailsElement>('details.contents')!;
    const step=(n:number,direction:number)=>preview(n).querySelector<HTMLButtonElement>('[data-picture-page-step="'+direction+'"]');
    await vi.waitFor(()=>expect(heading(3)).toBeTruthy());
    expect(step(1,-1)).toBeNull();expect(step(3,1)).toBeNull();
    expect(step(1,1)?.textContent).toContain('2 \u00b7 \u0644\u0648\u062d\u0629 2');
    const indexTitle=document.querySelectorAll<HTMLElement>('.picture-index button span')[1];
    for(const title of [indexTitle,heading(2).querySelector('span'),step(1,1)?.querySelector('span'),
      timeline(2).querySelector('summary span'),preview(2).querySelector('.picture-transcript summary span')]){
      expect(title?.textContent).toBe('\u0644\u0648\u062d\u0629 2');
      expect(title?.getAttribute('lang')).toBe('ar');
      expect(title?.getAttribute('dir')).toBe('auto');
    }
    timeline(1).open=true;
    await vi.waitFor(()=>expect(timeline(1).querySelector('img')?.alt).toBe('Exact alt 1'));
    timeline(1).querySelector<HTMLButtonElement>('.picture-play')!.click();
    step(1,1)!.focus();step(1,1)!.click();
    expect(document.activeElement).toBe(heading(2));
    expect(timeline(1).open).toBe(false);
    expect(timeline(1).querySelector('.picture-play')?.textContent).toBe('\u64ad\u653e');
    expect(timeline(2).open).toBe(false);
    expect(timeline(2).querySelector('img')).toBeNull();
    const transcript=preview(2).querySelector<HTMLDetailsElement>('.picture-transcript')!;
    transcript.open=true;
    expect(transcript.textContent).toContain('Authored child 2');
    expect(transcript.textContent).toContain('Authored parent 2');
    const staticPrint=preview(2).querySelector('.picture-print-transcript')!;
    for(const scope of [transcript,staticPrint]){
      const paragraphs=[...scope.querySelectorAll('p')];
      expect(paragraphs).toHaveLength(3);
      const description=paragraphs[0].querySelector('span')!;
      expect(description.textContent).toBe('Exact alt 2');
      expect(description.lang).toBe('ar');
      expect(description.dir).toBe('auto');
      expect(paragraphs.slice(1).map(p=>p.textContent)).toEqual(['Authored child 2','Authored parent 2']);
      expect(scope.querySelector('img')).toBeNull();
    }
    expect(preview(3).querySelector('[data-picture-transcript-illustration]')).toBeNull();
    expect(timeline(2).querySelector('img')).toBeNull();
    step(2,1)!.click();expect(document.activeElement).toBe(heading(3));
    step(3,-1)!.click();expect(document.activeElement).toBe(heading(2));
    expect(transcript.open).toBe(true);
    timeline(2).open=true;
    await vi.waitFor(()=>expect(timeline(2).querySelector('img')?.alt).toBe('Exact alt 2'));
    expect(timeline(2).querySelector('img')?.getAttribute('src')).toBe('./art/plate-2.png');
    expect(timeline(2).querySelector('.picture-play')?.textContent).toBe('\u64ad\u653e');
    const frame=timeline(2).querySelector<HTMLDetailsElement>('[data-reader-picture-frame-text]')!;
    const words=frame.querySelector<HTMLElement>('[data-reader-picture-frame-words]')!;
    const cueNext=timeline(2).querySelector<HTMLButtonElement>('.picture-next')!;
    const cuePrevious=timeline(2).querySelector<HTMLButtonElement>('.picture-prev')!;
    const slider=timeline(2).querySelector<HTMLInputElement>('input[type=range]')!;
    expect(frame.open).toBe(false);
    expect(words.getAttribute('aria-live')).toBe('off');
    expect(words.textContent).toBe('');
    frame.open=true;frame.dispatchEvent(new Event('toggle'));
    expect(words.textContent).not.toMatch(/Authored child|Authored parent/);
    cueNext.click();
    expect(slider.value).toBe('500');
    expect(words.textContent).toBe('Authored child 2');
    expect(words.firstElementChild?.getAttribute('lang')).toBe('ar');
    expect(words.firstElementChild?.getAttribute('dir')).toBe('auto');
    const unchanged=words.firstElementChild;
    slider.value='700';slider.dispatchEvent(new Event('input'));
    expect(words.firstElementChild).toBe(unchanged);
    cueNext.click();
    expect(slider.value).toBe('1800');
    expect([...words.children].map(item=>item.textContent)).toEqual(['Authored child 2','Authored parent 2']);
    cuePrevious.click();
    expect(slider.value).toBe('500');
    expect(words.textContent).toBe('Authored child 2');
    expect(timeline(2).querySelector('.picture-play')?.textContent).toBe('\u64ad\u653e');
    frame.open=false;frame.dispatchEvent(new Event('toggle'));
    expect(words.textContent).toBe('');
    const stale=step(2,1)!;
    history.replaceState(null,'','#read/book/edition/other');
    window.dispatchEvent(new Event('hashchange'));
    stale.click();
    expect(document.querySelector('.prose')?.textContent).toBe('Other chapter body');
    expect(heading(3)).toBeNull();
  }finally{vi.unstubAllGlobals();document.body.replaceChildren();}
});
// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('announces only the final sample page and offers only exact locally included full editions',async()=>{
  const chapter=(id:string,text:string)=>({id,title:id,paragraphs:[text]});
  const first=chapter('opening','Sample opener');
  const last=chapter('ending','x'.repeat(620)+'FINAL SAMPLE');
  const trial={id:'sample',label:'Sample',format:'web',sample:true,purchase:'https://example.invalid/buy',chapters:[first,last]};
  const full={id:'approved-full',label:'Locally included full',format:'web',sample:false,chapters:[chapter('full-start','FULL TEXT')]};
  const catalog={version:1,authors:[{id:'author',name:'Fixture'}],works:[
    {id:'alone',author:'author',title:'Same Title',editions:[trial]},
    {id:'available',author:'author',title:'Same Title',editions:[trial,full]},
  ]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/alone/sample/opening');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(catalog))));
  const notice=()=>document.querySelector<HTMLElement>('.sample-end');
  const status=()=>document.querySelector<HTMLElement>('.pager [role="status"]')!;
  const endText='\u8bd5\u8bfb\u5230\u6b64\u7ed3\u675f';
  const go=(hash:string)=>{
    history.replaceState(null,'',hash);
    window.dispatchEvent(new Event('hashchange'));
  };
  try{
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(()=>expect(document.querySelector('.prose')?.textContent).toBe('Sample opener'));
    expect(notice()).toBeNull();
    go('#read/alone/sample/ending');
    const select=document.querySelector<HTMLSelectElement>('.pager select')!;
    select.value='compact';select.dispatchEvent(new Event('change'));
    expect(notice()?.hidden).toBe(true);
    expect(status().textContent).toBe('');
    const [previous,next]=document.querySelectorAll<HTMLButtonElement>('.pager .link-row button');
    next.focus();next.click();
    expect(document.querySelector('.prose')?.textContent).toContain('FINAL SAMPLE');
    expect(document.activeElement).toBe(next);
    expect(status().textContent).toContain('2 / 2');
    expect(status().textContent).toContain(endText);
    expect(notice()?.hidden).toBe(false);
    expect(notice()?.textContent).toContain('\u672c\u5730\u4e66\u5e93\u672a\u5305\u542b');
    expect(notice()?.querySelector('a')).toBeNull();
    expect(document.querySelector('.prose')?.textContent).not.toContain('FULL TEXT');
    previous.click();
    expect(notice()?.hidden).toBe(true);
    expect(status().textContent).not.toContain(endText);

    go('#read/available/sample/ending');
    expect(notice()?.hidden).toBe(true);
    document.querySelectorAll<HTMLButtonElement>('.pager .link-row button')[1].click();
    const anchors=[...notice()!.querySelectorAll('a')];
    expect(anchors.map(anchor=>anchor.getAttribute('href'))).toEqual(['#read/available/approved-full/full-start']);
    expect(anchors[0].textContent).toContain('Locally included full');
    expect(document.querySelector('.prose')?.textContent).not.toContain('FULL TEXT');
    go(anchors[0].getAttribute('href')!);
    expect(document.querySelector('.prose')?.textContent).toBe('FULL TEXT');
    expect(notice()).toBeNull();
  }finally{vi.unstubAllGlobals();document.body.replaceChildren();}
});
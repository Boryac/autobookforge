// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect,it,vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('shows only explicitly requested anchored public revision excerpts and keeps the original chapter active', async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#catalog');
  vi.stubGlobal('fetch',vi.fn(async()=>({ok:false})));
  const chapter=(text:string)=>({id:'one',title:'Opening',paragraphs:['Left anchor',text,'Right anchor']});
  const edition=(id:string,text:string,supersedes?:string)=>({id,label:id,format:'web',supersedes,chapters:[chapter(text)]});
  const catalog=(ed:ReturnType<typeof edition>)=>({version:1,authors:[{id:'author',name:'Fixture'}],
    works:[{id:'work',title:'Example',author:'author',editions:[ed]}]});
  const fill=(input:HTMLInputElement,value:unknown)=>{
    Object.defineProperty(input,'files',{configurable:true,value:[new File([JSON.stringify(value)],'local.json',{type:'application/json'})]});
    input.dispatchEvent(new Event('change'));
  };
  try {
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    fill(document.querySelector<HTMLInputElement>('#import')!,catalog(edition('old','Visible old')));
    await vi.waitFor(()=>expect(document.querySelector('#status')?.textContent).toContain('已打开本地书库'));
    history.replaceState(null,'','#read/work/old/one');
    window.dispatchEvent(new Event('hashchange'));
    const revision=[...document.querySelectorAll<HTMLInputElement>('input[type=file]')].find(input=>input.getAttribute('aria-label')?.includes('修订'))!;
    const data=JSON.stringify(catalog(edition('next','Visible <img> new','old')));
    revision.closest('details')!.open=true;
    const bytes=new TextEncoder().encode(data);
    Object.defineProperty(revision,'files',{configurable:true,value:[{size:bytes.byteLength,arrayBuffer:async()=>bytes.buffer}]});
    revision.dispatchEvent(new Event('change'));
    await vi.waitFor(()=>expect(document.querySelector('[data-revision-text-compare]')).not.toBeNull());
    const panel=document.querySelector<HTMLDetailsElement>('[data-revision-text-compare]')!;
    expect(panel.textContent).not.toContain('Visible <img> new');
    panel.open=true;panel.dispatchEvent(new Event('toggle'));
    expect(panel.querySelector('[data-revision-text-side=before] p')?.textContent).toBe('Visible old');
    expect(panel.querySelector('[data-revision-text-side=after] p')?.textContent).toBe('Visible <img> new');
    expect(panel.querySelector('img')).toBeNull();
    expect(location.hash).toBe('#read/work/old/one');
    expect(document.querySelector('.prose')?.textContent).toContain('Visible old');
  } finally {
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});

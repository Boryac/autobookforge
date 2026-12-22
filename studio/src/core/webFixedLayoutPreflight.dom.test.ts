// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('validates only selected fixed-layout inputs, shows copy-only CLI and discards changed replies', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const form:FormData[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  const urls:string[]=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string, opts?:RequestInit)=>{
    urls.push(url);
    if(url==='/api/fixed-layout-preflight'){
      form.push(opts!.body as FormData);
      return new Promise(resolve=>pending.push(resolve));
    }
    return {ok:true,json:async()=>({})};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const set=(sel:string,files:File[])=>{
      const input=document.querySelector<HTMLInputElement>(sel)!;
      Object.defineProperty(input,'files',{value:files,configurable:true});
      input.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const button=document.querySelector<HTMLButtonElement>('#btnFixedLayoutCheck')!;
    const status=document.querySelector<HTMLElement>('#fixedLayoutStatus')!;
    const handoff=document.querySelector<HTMLElement>('#fixedLayoutCli')!;
    set('#fixedLayoutManifest',[new File(['{}'],'pages.json')]);
    set('#fixedLayoutPngs',[new File(['sample'],'../invalid.png')]);
    button.click();
    expect(form).toHaveLength(0);
    set('#fixedLayoutPngs',[new File(['selected'],'tide.png')]);
    button.click();
    set('#fixedLayoutManifest',[new File(['{"edited":true}'],'current.json')]);
    button.click();
    expect(form.map(f=>(f.get('manifest') as File).name)).toEqual(['pages.json','current.json']);
    expect(form.every(f=>f.getAll('images').length===1&&!f.has('file'))).toBe(true);
    const reply=(hash:string)=>({ok:true,json:async()=>({schema:'autobookforge.web-fixed-layout-preflight.v1',
      manifest_sha256:hash.repeat(64),page_count:1,png_count:1,pixels:60000,pages_with_zones:1,ruby_spans:2,
      export_created:false,reader_verified:false,publication_approved:false})});
    pending[0](reply('a'));await vi.advanceTimersByTimeAsync(0);
    expect(handoff.hidden).toBe(true);
    expect(status.textContent).not.toContain('a'.repeat(64));
    pending[1](reply('b'));await vi.advanceTimersByTimeAsync(0);
    expect(handoff.hidden).toBe(false);
    expect(handoff.querySelector('code')!.textContent).toBe('autobookforge fixed-layout-edition "current.json" -o "fixed-proof.epub"');
    expect(status.textContent).toContain('未生成 EPUB');
    expect(status.textContent).toContain('b'.repeat(64));
    expect(urls).not.toContain('/api/upload');
  }finally{
    vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});

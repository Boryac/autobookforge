// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/pdf-facing-proof.html?raw';
import script from '../../../web/pdf-facing-proof.js?raw';

it('pins explicit physical page choices and displays only the checked local proof PNG', async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  const {deflateSync}=await vi.importActual<{deflateSync(input:Uint8Array):Uint8Array}>('node:zlib');
  vi.stubGlobal('crypto',webcrypto);
  const fetch=vi.fn();vi.stubGlobal('fetch',fetch);
  const create=vi.fn((_blob:Blob)=>'blob:facing');
  const revoke=vi.fn();
  vi.stubGlobal('URL',class extends URL {
    static createObjectURL=create;
    static revokeObjectURL=revoke;
  });
  const encode=new TextEncoder();
  const pin=async (data:Uint8Array)=>Array.from(new Uint8Array(await webcrypto.subtle.digest('SHA-256',new Uint8Array(data))),
    n=>n.toString(16).padStart(2,'0')).join('');
  const integer=(value:number)=>[value>>>24,(value>>>16)&255,(value>>>8)&255,value&255];
  const chunk=(tag:string,data:ArrayLike<number>)=>{
    const bytes=[...encode.encode(tag),...Array.from(data)];
    let crc=-1;for(const value of bytes){crc^=value;for(let i=0;i<8;i++)crc=(crc>>>1)^((crc&1)?0xedb88320:0);}
    return [...integer(data.length),...bytes,...integer(~crc)];
  };
  const header=[137,80,78,71,13,10,26,10,...chunk('IHDR',[...integer(577),...integer(360),8,0,0,0,0])];
  const payload=chunk('IDAT',deflateSync(new Uint8Array(578*360)));
  const ending=chunk('IEND',[]);
  const png=Uint8Array.from([...header,...payload,...ending]);
  const animated=Uint8Array.from([...header,...chunk('acTL',[0,0,0,2,0,0,0,0]),...payload,...ending]);
  const incomplete=Uint8Array.from([...header,...payload]);
  const pdf=encode.encode('%PDF-1.7 synthetic header fixture; real raster tested separately.');
  const sourceSha=await pin(pdf);
  const boxes_pt={MediaBox:[0,0,280,360],CropBox:[0,0,280,360],TrimBox:[12,14,268,346],BleedBox:[6,7,274,353]};
  const report={schema:'autobookforge.local-pdf-facing-proof.v1',source_sha256:sourceSha,source_bytes:pdf.length,
    png_sha256:await pin(png),png_bytes:png.length,png_width:577,png_height:360,dpi:72,binding_gutter_mm:'6',
    binding_gutter_px:17,binding_axis_px:288,geometry:[
      {page:3,position:'left',page_bounds_px:[0,0,280,360],boxes_pt,
        trim_guide_px:[12,14,268,346],bleed_guide_px:[6,7,274,353]},
      {page:2,position:'right',page_bounds_px:[297,0,577,360],boxes_pt,
        trim_guide_px:[309,14,565,346],bleed_guide_px:[303,7,571,353]},
    ],guides:{trim_rgb:[19,92,217],bleed_rgb:[202,40,45],binding_rgb:[22,107,65]},
    annotations_rendered:false,print_certified:false,logical_parity:{
      basis:'one-based PDF sequence; printed labels not interpreted',binding_edge:'right',first_pdf_page:'recto',
      positions:{left:{pdf_page:3,side:'recto'},right:{pdf_page:2,side:'verso'}},declared_recto_chapter_openings:[3],
    }};
  const at=<T extends HTMLElement>(key:string)=>document.querySelector<T>('[data-proof="'+key+'"]')!;
  const set=(key:string,value:string)=>{
    const field=at<HTMLInputElement|HTMLSelectElement>(key);field.value=value;
    field.dispatchEvent(new Event(field.tagName==='SELECT'?'change':'input'));
  };
  const select=(key:string,name:string,bytes:Uint8Array)=>{
    const file=new File([new Uint8Array(bytes)],name);
    Object.defineProperty(file,'arrayBuffer',{value:async()=>new Uint8Array(bytes).buffer});
    const input=at<HTMLInputElement>(key);
    Object.defineProperty(input,'files',{configurable:true,value:[file]});
    input.dispatchEvent(new Event('change'));
  };
  try{
    new Function('document',script)(document);
    const decode=vi.fn(async()=>{});
    Object.defineProperty(at<HTMLImageElement>('image'),'decode',{value:decode});
    select('pdf','authors-private-draft.pdf',pdf);
    set('left','3');set('right','2');set('binding','right');set('first','recto');
    set('openings','3');set('dpi','72');set('gap','6');
    const command=at<HTMLTextAreaElement>('command');
    at<HTMLButtonElement>('prepare').click();
    await vi.waitFor(()=>expect(command.value).toContain('--sha256 '+sourceSha+' --left 3 --right 2'));
    expect(command.value).toContain('--binding-edge right --first-pdf-page recto --chapter-opening 3 -- $abfPdf $abfProof');
    expect(command.value).not.toContain('authors-private-draft.pdf');
    // A changed receipt cannot qualify the output even if its PNG digest is present.
    const choose=(card:unknown)=>select('receipt','proof.json',encode.encode(JSON.stringify(card)));
    choose({...report,binding_axis_px:289});
    select('png','proof.png',png);
    at<HTMLButtonElement>('verify').click();
    await vi.waitFor(()=>expect(at('verify-status').textContent).toContain('不符'));
    expect(create).not.toHaveBeenCalled();
    // A numerically contained but incorrect guide cannot merely echo a forged rectangle.
    choose({...report,geometry:[{...report.geometry[0],trim_guide_px:[13,14,268,346]},report.geometry[1]]});
    at<HTMLButtonElement>('verify').click();
    await vi.waitFor(()=>expect(at('verify-status').textContent).toContain('不符'));
    expect(create).not.toHaveBeenCalled();
    choose(report);
    const changed=new Uint8Array(png);changed[changed.length-1]^=1;
    select('png','proof.png',changed);
    at<HTMLButtonElement>('verify').click();
    await vi.waitFor(()=>expect(at('verify-status').textContent).toContain('不符'));
    expect(create).not.toHaveBeenCalled();
    for (const invalid of [animated,incomplete]){
      choose({...report,png_sha256:await pin(invalid),png_bytes:invalid.length});
      select('png','proof.png',invalid);
      at<HTMLButtonElement>('verify').click();
      await vi.waitFor(()=>expect(at('verify-status').textContent).toContain('不符'));
      expect(create).not.toHaveBeenCalled();
    }
    choose(report);
    select('png','proof.png',png);
    decode.mockRejectedValueOnce(new Error('decoder rejected'));
    at<HTMLButtonElement>('verify').click();
    await vi.waitFor(()=>expect(at('verify-status').textContent).toContain('无法解码'));
    expect(at('preview').hidden).toBe(true);
    expect(revoke).toHaveBeenCalledTimes(1);

    let finish=()=>{};
    decode.mockImplementationOnce(()=>new Promise<void>(resolve=>{finish=resolve;}));
    at<HTMLButtonElement>('verify').click();
    await vi.waitFor(()=>expect(decode).toHaveBeenCalledTimes(2));
    expect(at('preview').hidden).toBe(true);
    set('left','4');
    expect(revoke).toHaveBeenCalledTimes(2);
    finish();
    await vi.waitFor(()=>expect(at<HTMLButtonElement>('verify').disabled).toBe(false));
    expect(at('preview').hidden).toBe(true);
    expect(command.value).toBe('');
    set('left','3');
    at<HTMLButtonElement>('verify').click();
    await vi.waitFor(()=>expect(at('preview').hidden).toBe(false));
    expect(at<HTMLImageElement>('image').src).toBe('blob:facing');
    expect(create).toHaveBeenCalledTimes(3);
    set('left','4');
    expect(at('preview').hidden).toBe(true);
    expect(revoke).toHaveBeenCalledTimes(3);
    expect(fetch).not.toHaveBeenCalled();
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();document.body.innerHTML='';}
});

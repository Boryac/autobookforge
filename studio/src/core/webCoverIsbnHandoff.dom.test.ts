// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/cover-isbn.html?raw';
import script from '../../../web/cover-isbn.js?raw';

it('prepares proof commands only for an explicit existing ISBN and a fresh exact local preview', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  vi.stubGlobal('crypto',webcrypto);
  const fetch=vi.fn();vi.stubGlobal('fetch',fetch);
  const reader=new TextEncoder();
  const sha=async (value:Uint8Array)=>Array.from(new Uint8Array(await webcrypto.subtle.digest('SHA-256',
    new Uint8Array(value))),n=>n.toString(16).padStart(2,'0')).join('');
  const back=Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAEElEQVR4AQEFAPr/AAD/AP8EAQH/91/JVQAAAABJRU5ErkJggg=="),c=>c.charCodeAt(0));
  const pin=await sha(back);
  const proof={schema:'autobookforge.author-cover-isbn-placement.v1',source_sha256:pin,source_bytes:back.length,
    source_pixels:[1,1],isbn13:'9780110002224',ean13_modules:95,modules_sha256:'d'.repeat(64),quiet_zone_modules:[11,7],
    module_width_mm:'0.33',symbol_mm:['37.29','25.93'],back_trim_mm:['100','100'],symbol_origin_mm:['45','50'],
    safe_inset_mm:'5',reserved_source_box_px:[0,0,1,1],opaque_white_under_symbol:true,
    isbn_assignment_verified:false,scan_certified:false,print_certified:false};
  const canonical=Object.fromEntries(Object.entries(proof).sort(([a],[b])=>a<b?-1:a>b?1:0));
  const accept=await sha(reader.encode(JSON.stringify(canonical)));
  const documentProof={...proof,accept,state:'preview'};
  const find=<T extends HTMLElement>(id:string)=>document.querySelector<T>('#coverIsbn'+id)!;
  const type=(id:string,value:string)=>{
    const input=find<HTMLInputElement>(id);input.value=value;input.dispatchEvent(new Event('input'));
  };
  const select=(id:string,label:string,bytes:Uint8Array)=>{
    const file=new File([new Uint8Array(bytes)],label);
    Object.defineProperty(file,'arrayBuffer',{value:async()=>new Uint8Array(bytes).buffer});
    const input=find<HTMLInputElement>(id);
    Object.defineProperty(input,'files',{value:[file],configurable:true});
    input.dispatchEvent(new Event('change'));
  };
  try{
    new Function('document',script)(document);
    select('Source','back-cover.png',back);
    type('Digits','9790060115615');type('Width','100.000');type('Height','100');
    type('X','45');type('Y','50');type('Inset','5');
    const check=find<HTMLButtonElement>('Preview'), apply=find<HTMLButtonElement>('Apply');
    const previewCommand=find<HTMLTextAreaElement>('PreviewCommand'),applyCommand=find<HTMLTextAreaElement>('ApplyCommand');
    find<HTMLInputElement>('Use').click();check.click();
    expect(previewCommand.hidden).toBe(true);
    type('Digits','978-0-11-000222-4');
    check.click();expect(previewCommand.hidden).toBe(true);
    find<HTMLInputElement>('Use').click();check.click();
    await vi.waitFor(()=>expect(previewCommand.hidden).toBe(false));
    expect(previewCommand.value).toContain('--sha256 '+pin+' --isbn 9780110002224 --width-mm 100 --height-mm 100');
    expect(previewCommand.value).not.toContain('--output');
    const choose=(saved:unknown)=>select('Receipt','preview.json',reader.encode(JSON.stringify(saved)));
    choose({...documentProof,accept:'1'.repeat(64)});
    find<HTMLInputElement>('Accept').click();apply.click();
    await vi.waitFor(()=>expect(find('ApplyStatus').textContent).toContain('不符'));
    expect(applyCommand.hidden).toBe(true);
    choose(documentProof);
    expect(find<HTMLInputElement>('Accept').checked).toBe(false);
    apply.click();expect(applyCommand.hidden).toBe(true);
    find<HTMLInputElement>('Accept').click();apply.click();
    await vi.waitFor(()=>expect(applyCommand.hidden).toBe(false));
    expect(applyCommand.value).toContain('"--output=$abfSvg" --accept '+accept+' -- $abfCover');
    expect(applyCommand.value).not.toContain('back-cover.png');
    type('X','46');
    expect(applyCommand.value).toBe('');
    expect(previewCommand.value).toBe('');
    expect(fetch).not.toHaveBeenCalled();
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();document.body.innerHTML='';}
});

// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/cover-promo.html?raw';
import script from '../../../web/cover-promo.js?raw';

const encode=new TextEncoder();
const sourceBytes=Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAEElEQVR4AQEFAPr/AAD/AP8EAQH/91/JVQAAAABJRU5ErkJggg=="),c=>c.charCodeAt(0));

it('pins the exact authored use, then verifies selected native-shaped files without network or execution', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  const {deflateSync}=await vi.importActual<{deflateSync(input:Uint8Array):Uint8Array}>('node:zlib');
  vi.stubGlobal('crypto',webcrypto);
  const fetch=vi.fn();vi.stubGlobal('fetch',fetch);
  const click=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  const pin=async (value:Uint8Array)=>{
    const bytes=await webcrypto.subtle.digest('SHA-256',new Uint8Array(value));
    return Array.from(new Uint8Array(bytes),n=>n.toString(16).padStart(2,'0')).join('');
  };
  const integer=(number:number)=>[number>>>24,(number>>>16)&255,(number>>>8)&255,number&255];
  const chunk=(tag:string,data:ArrayLike<number>)=>{
    const bytes=[...encode.encode(tag),...Array.from(data)];
    let crc=-1;
    for(const value of bytes){
      crc^=value;
      for(let i=0;i<8;i++) crc=(crc>>>1)^((crc&1)?0xedb88320:0);
    }
    return [...integer(data.length),...bytes,...integer(~crc)];
  };
  // Genuine PNG bytes with known dimensions. Native renderer correctness is verified separately.
  const blank=(width:number,height:number)=>Uint8Array.from([
    ...sourceBytes.slice(0,8),...chunk('IHDR',[...integer(width),...integer(height),8,0,0,0,0]),
    ...chunk('IDAT',deflateSync(new Uint8Array((width+1)*height))),...chunk('IEND',[]),
  ]);
  const square=blank(1080,1080),portrait=blank(1080,1440);
  const sourcePin=await pin(sourceBytes);
  const scope='审阅用 "不要执行" ; & 控制符保持原样';
  const expectedUse=btoa(String.fromCharCode(...encode.encode(scope)));
  const native={schema:'autobookforge.cover-promo.v1',source:'cover.png',source_sha256:sourcePin,
    source_pixels:[1,1],recorded_intended_use:scope,renderer:'Pillow 11.1.0',added_copy:false,publication_approved:false,
    outputs:[
      {file:'promo-square.png',canvas_pixels:[1080,1080],cover_rect_xywh:[539,539,1,1],sha256:await pin(square)},
      {file:'promo-portrait.png',canvas_pixels:[1080,1440],cover_rect_xywh:[539,719,1,1],sha256:await pin(portrait)},
    ]};
  const input=(id:string)=>document.querySelector<HTMLInputElement>('#'+id)!;
  const button=(id:string)=>document.querySelector<HTMLButtonElement>('#'+id)!;
  const file=(name:string,bytes:Uint8Array)=>{
    const local=new File([new Uint8Array(bytes)],name);
    Object.defineProperty(local,'arrayBuffer',{value:async()=>new Uint8Array(bytes).buffer});
    return local;
  };
  const select=(id:string,files:File[])=>{
    Object.defineProperty(input(id),'files',{value:files,configurable:true});
    input(id).dispatchEvent(new Event('change'));
  };
  const type=(id:string,value:string)=>{
    input(id).value=value;
    input(id).dispatchEvent(new Event('input'));
  };
  try{
    new Function('document',script)(document);
    select('promoSource',[file('cover.png',sourceBytes)]);
    type('promoUse',scope);
    const command=document.querySelector<HTMLTextAreaElement>('#promoCommand')!;
    button('promoPrepare').click();
    expect(command.hidden).toBe(true);
    input('promoConsent').click();
    button('promoPrepare').click();
    await vi.waitFor(()=>expect(command.hidden).toBe(false));
    expect(command.value).toContain('--sha256 '+sourcePin+' --use-utf8-base64 '+expectedUse);
    expect(command.value).toContain("-- $abfCover 'promos'");
    expect(command.value).not.toContain(scope);
    const selectReceipt=(value:unknown)=>select('promoReceipt',[file('receipt.json',encode.encode(JSON.stringify(value)))]);
    const validFiles=[file('promo-portrait.png',portrait),file('promo-square.png',square)];
    selectReceipt(native);
    const tampered=new Uint8Array(square);tampered[tampered.length-1]^=1;
    select('promoOutputs',[validFiles[0],file('promo-square.png',tampered)]);
    button('promoVerify').click();
    await vi.waitFor(()=>expect(document.querySelector('#promoVerifyStatus')!.textContent).toContain('不符'));
    expect(document.querySelector('#promoChecks')!.children).toHaveLength(0);
    select('promoOutputs',validFiles);
    selectReceipt({...native,outputs:[{...native.outputs[0],cover_rect_xywh:[531,539,1,1]},native.outputs[1]]});
    button('promoVerify').click();
    await vi.waitFor(()=>expect(document.querySelector('#promoVerifyStatus')!.textContent).toContain('不符'));
    selectReceipt(native);
    button('promoVerify').click();
    await vi.waitFor(()=>expect(document.querySelector('#promoChecks')!.children).toHaveLength(2));
    expect(document.querySelector('#promoChecks')!.textContent).toContain('1080 × 1440');
    expect(document.querySelector('#promoChecks')!.textContent).not.toContain(scope);
    input('promoStory').click();
    expect(command.value).toBe('');
    expect(document.querySelector('#promoChecks')!.children).toHaveLength(0);
    expect(input('promoConsent').checked).toBe(false);
    input('promoConsent').click();
    button('promoPrepare').click();
    await vi.waitFor(()=>expect(command.value).toContain(' --story -- $abfCover'));
    expect(fetch).not.toHaveBeenCalled();
    expect(click).not.toHaveBeenCalled();
  } finally {vi.restoreAllMocks();vi.unstubAllGlobals();document.body.innerHTML='';}
});

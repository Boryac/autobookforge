// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/registered-figure.js?raw';

it('checks explicitly selected registry files locally and emits only the existing figure declaration', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  vi.stubGlobal('crypto',webcrypto);
  const fetch=vi.fn();vi.stubGlobal('fetch',fetch);
  const create=vi.fn((_blob:Blob)=>'blob:manifest');
  vi.stubGlobal('URL',class extends URL{
    static createObjectURL=create;
    static revokeObjectURL=vi.fn();
  });
  const click=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  const png=Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAEElEQVR4AQEFAPr/AAD/AP8EAQH/91/JVQAAAABJRU5ErkJggg=='),
    ch=>ch.charCodeAt(0));
  const encoder=new TextEncoder();
  const evidence=encoder.encode('Private editorial evidence for synthetic fixture.');
  const digest=async (bytes:Uint8Array)=>Array.from(new Uint8Array(await webcrypto.subtle.digest('SHA-256',new Uint8Array(bytes))),
    n=>n.toString(16).padStart(2,'0')).join('');
  const pngPin=await digest(png);
  const registry={schema:'autobookforge.local-assets.v1',assets:{plate:{
    png:'art.png',png_sha256:pngPin,evidence:'evidence.txt',evidence_sha256:await digest(evidence),
    source_label:'Fixture source',credit:'Fixture attribution',human_use_scope:'Synthetic local sample',
  }}};
  const serialized=JSON.stringify(registry);
  const id=(name:string)=>document.querySelector<HTMLInputElement>('[data-figure-input="'+name+'"]')!;
  const attach=(field:string,name:string,bytes:Uint8Array)=>{
    const file=new File([new Uint8Array(bytes)],name);
    Object.defineProperty(file,'arrayBuffer',{value:async()=>new Uint8Array(bytes).buffer});
    Object.defineProperty(id(field),'files',{configurable:true,value:[file]});
    id(field).dispatchEvent(new Event('change'));
  };
  const set=(field:string,value:string)=>{
    id(field).value=value;
    id(field).dispatchEvent(new Event('input'));
  };
  const select=()=>{
    id('asset').value='plate';
    id('asset').dispatchEvent(new Event('change'));
  };
  const download=document.querySelector<HTMLButtonElement>('[data-figure-download]')!;
  const status=()=>document.querySelector('[data-figure-status]')!.textContent;
  try{
    new Function('document',script)(document);
    attach('registry','registry.json',encoder.encode(serialized.replace('"credit":','"cre\\u0064it":"forged","credit":')));
    await vi.waitFor(()=>expect(status()).toContain('重名'));
    expect(id('asset').disabled).toBe(true);
    attach('registry','registry.json',encoder.encode(serialized));
    await vi.waitFor(()=>expect(id('asset').disabled).toBe(false));
    select();
    attach('image','art.png',png);
    attach('evidence','evidence.txt',encoder.encode('changed proof'));
    set('chapter','0');set('location','Opening');set('alt','Green mark');set('caption','Plate');
    download.click();
    expect(create).not.toHaveBeenCalled();
    id('consent').click();download.click();
    await vi.waitFor(()=>expect(status()).toContain('摘要不符'));
    expect(create).not.toHaveBeenCalled();
    attach('evidence','evidence.txt',evidence);
    expect(id('consent').checked).toBe(false);
    id('consent').click();download.click();
    set('location','Changed after action');
    await vi.waitFor(()=>expect(download.disabled).toBe(false));
    expect(create).not.toHaveBeenCalled();
    set('location','Opening');id('consent').click();download.click();
    await vi.waitFor(()=>expect(create).toHaveBeenCalledTimes(1));
    const body=await new Promise<string>((resolve,reject)=>{
      const reader=new FileReader();
      reader.onload=()=>resolve(String(reader.result));
      reader.onerror=reject;
      reader.readAsText(create.mock.calls[0][0]);
    });
    expect(JSON.parse(body)).toEqual({chapter_index:0,placement:'chapter_opener',chapter_title:'Opening',
      png:'art.png',sha256:pngPin,alt:'Green mark',caption:'Plate | Fixture attribution'});
    expect(body).not.toContain('evidence');
    expect(body).not.toContain('Synthetic local sample');
    expect(click).toHaveBeenCalledTimes(1);
    expect(fetch).not.toHaveBeenCalled();
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();document.body.innerHTML='';}
});

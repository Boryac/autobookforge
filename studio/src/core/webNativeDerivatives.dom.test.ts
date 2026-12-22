// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/illustrations/index.html?raw';
import script from '../../../web/illustrations/native-derivatives.js?raw';

it('downloads explicit full-image operations bound to the exact local source bytes, not a canvas result', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  vi.stubGlobal('crypto',webcrypto);
  const fetch=vi.fn();vi.stubGlobal('fetch',fetch);
  const create=vi.fn((_blob:Blob)=>'blob:manifest');
  vi.stubGlobal('URL',class extends URL {
    static createObjectURL=create;
    static revokeObjectURL=vi.fn();
  });
  const click=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  const bytes=Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAEElEQVR4AQEFAPr/AAD/AP8EAQH/91/JVQAAAABJRU5ErkJggg=="),c=>c.charCodeAt(0));
  const pin=Array.from(new Uint8Array(await webcrypto.subtle.digest('SHA-256',bytes)),
    n=>n.toString(16).padStart(2,'0')).join('');
  const file=(name:string)=>{
    const local=new File([bytes],name);
    Object.defineProperty(local,'arrayBuffer',{value:async()=>new Uint8Array(bytes).buffer});
    return local;
  };
  const source=document.querySelector<HTMLInputElement>('#nativeDerivativeSources')!;
  const consent=document.querySelector<HTMLInputElement>('#nativeDerivativeConsent')!;
  const button=document.querySelector<HTMLButtonElement>('#nativeDerivativeDownload')!;
  const status=()=>document.querySelector('#nativeDerivativeStatus')!.textContent;
  const select=(names:string[])=>{
    Object.defineProperty(source,'files',{value:names.map(file),configurable:true});
    source.dispatchEvent(new Event('change'));
  };
  const set=(index:number,name:string,value:string)=>{
    const control=document.querySelectorAll<HTMLInputElement|HTMLSelectElement>(
      '[data-native-derivative-field="'+name+'"]')[index];
    control.value=value;
    control.dispatchEvent(new Event(name==='mode'?'change':'input'));
  };
  try{
    new Function('document',script)(document);
    select(['source.png','SOURCE.PNG']);
    expect(status()).toContain('不重合');
    select(['colour.png','transparent.png']);
    expect(document.querySelector('#nativeDerivativeRows')!.children).toHaveLength(2);
    set(0,'width','18');set(0,'height','18');set(0,'output','print-fit.png');
    set(1,'width','20');set(1,'height','20');set(1,'mode','grayscale-fit');set(1,'output','PRINT-FIT.PNG');
    consent.click();button.click();
    expect(create).not.toHaveBeenCalled();
    set(1,'output','eink-fit.png');
    expect(consent.checked).toBe(false);
    consent.click();button.click();
    set(1,'width','21');
    await vi.waitFor(()=>expect(button.disabled).toBe(false));
    expect(create).not.toHaveBeenCalled();
    set(1,'width','20');
    consent.click();button.click();
    await vi.waitFor(()=>expect(create).toHaveBeenCalledTimes(1));
    const result=await new Promise<string>((resolve,reject)=>{
      const reader=new FileReader();
      reader.onload=()=>resolve(String(reader.result));reader.onerror=reject;
      reader.readAsText(create.mock.calls[0][0]);
    });
    expect(JSON.parse(result)).toEqual({schema:'autobookforge.asset-derivatives.v1',assets:[
      {source:'colour.png',source_sha256:pin,operation:'fit',fit_box:[18,18],output:'print-fit.png'},
      {source:'transparent.png',source_sha256:pin,operation:'grayscale-fit',fit_box:[20,20],output:'eink-fit.png'},
    ]});
    expect(document.querySelector<HTMLElement>('#nativeDerivativeCommand')!.hidden).toBe(false);
    expect(click).toHaveBeenCalledTimes(1);
    expect(fetch).not.toHaveBeenCalled();
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();document.body.innerHTML='';}
});

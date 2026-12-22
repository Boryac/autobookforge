// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/print-link.js?raw';

it('pins actual local bytes in fixed QR prepare and verify commands without sharing the URL or paths',async()=>{
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  const outbound=vi.fn();
  vi.stubGlobal('fetch',outbound);
  vi.stubGlobal('crypto',webcrypto);
  const page=new DOMParser().parseFromString(html,'text/html');
  expect(page.querySelector('script[src="/web/print-link.js"]')).not.toBeNull();
  document.body.innerHTML=page.body.innerHTML;
  const bytes=(s:string)=>new TextEncoder().encode(s);
  const sum=async (data:Uint8Array<ArrayBuffer>)=>Array.from(new Uint8Array(await webcrypto.subtle.digest('SHA-256',data)),
    b=>b.toString(16).padStart(2,'0')).join('');
  const local=bytes('{"chapter_index":0,"label":"示意","url":"https://example.org/books/sample"}');
  const artifact=bytes('explicit EPUB file contents');
  function file(data:Uint8Array<ArrayBuffer>,name:string) {
    const picked=new File([data],name);
    Object.defineProperty(picked,'arrayBuffer',{value:async()=>data.buffer});
    return picked;
  }
  try {
    new Function('document',script)(document);
    const el=<E extends HTMLElement>(id:string)=>document.querySelector<E>('#'+id)!;
    function select(id:string,picked:File) {
      const target=el<HTMLInputElement>(id);
      Object.defineProperty(target,'files',{configurable:true,value:[picked]});
      target.dispatchEvent(new Event('change'));
    }
    function input(id:string,value:string) {
      const target=el<HTMLInputElement>(id);
      target.value=value;
      target.dispatchEvent(new Event('input'));
    }
    const trigger=el<HTMLButtonElement>('btnPrintLinkHandoff');
    const command=el<HTMLTextAreaElement>('printLinkCommand');
    const status=el('printLinkHandoffStatus');
    select('printLinkManifest',file(local,"literal '$name.json"));
    select('printLinkEpub',file(artifact,'artifact.epub'));
    input('printLinkEpubPin','a'.repeat(64));
    trigger.click();
    await vi.waitFor(()=>expect(status.textContent).toContain('不一致'));
    expect(command.hidden).toBe(true);
    input('printLinkEpubPin',await sum(artifact));
    input('printLinkDirectory','proof;command');
    trigger.click();
    expect(command.hidden).toBe(true);
    input('printLinkDirectory','proof-safe');
    trigger.click();
    await vi.waitFor(()=>expect(command.hidden).toBe(false));
    expect(command.value).toContain('--manifest-sha256 '+await sum(local));
    expect(command.value).toContain('--epub-sha256 '+await sum(artifact));
    expect(command.value).toContain('--size-mm 45 -- "$abfManifest"');
    expect(command.value).toContain('if ($LASTEXITCODE -eq 0)');
    expect(command.value).not.toContain('example.org');
    expect(command.value).not.toContain("literal '$name.json");
    expect(status.textContent).toContain('尚未生成二维码');
    input('printLinkMm','46');
    expect(command.hidden).toBe(true);
    expect(outbound).not.toHaveBeenCalled();
  } finally {
    vi.unstubAllGlobals();
    document.body.innerHTML='';
  }
},30_000);

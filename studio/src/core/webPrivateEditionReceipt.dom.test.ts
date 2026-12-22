// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/private-edition.js?raw';

it('accepts complete private-create receipts only for the exact ZIP and keeps restore explicit and local', async () => {
  const {webcrypto}=await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  vi.stubGlobal('crypto',webcrypto);
  const outbound=vi.fn();
  vi.stubGlobal('fetch',outbound);
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const data=new TextEncoder().encode('selected ZIP bytes');
  const pin=Array.from(new Uint8Array(await webcrypto.subtle.digest('SHA-256',data)),
    n=>n.toString(16).padStart(2,'0')).join('');
  const archive=new File([data],'snapshot.zip');
  const read=vi.fn(async()=>data.buffer);
  Object.defineProperty(archive,'arrayBuffer',{value:read});
  const receipt={
    schema:'autobookforge.private-edition-snapshot.v1',
    members:{
      source:{name:'稿件.txt',bytes:101,sha256:'a'.repeat(64)},
      configuration:{name:'Bookfile.toml',bytes:234,sha256:'b'.repeat(64)},
      epub:{name:'交付.epub',bytes:456,sha256:'c'.repeat(64)},
    },
    archive_sha256:pin,state:'archived_locally_only',
    source_export_lineage_verified:false,publication_approved:false,
  };
  try {
    new Function('document',script)(document);
    const file=document.querySelector<HTMLInputElement>('#privateArchive')!;
    const input=document.querySelector<HTMLInputElement|HTMLTextAreaElement>('#privateArchivePin')!;
    const button=document.querySelector<HTMLButtonElement>('#privatePrepareRestore')!;
    const command=document.querySelector<HTMLTextAreaElement>('#privateRestoreCommand')!;
    const status=document.querySelector<HTMLElement>('#privateRestoreStatus')!;
    Object.defineProperty(file,'files',{configurable:true,value:[archive]});
    file.dispatchEvent(new Event('change'));
    const enter=(value:string)=>{
      input.value=value;
      input.dispatchEvent(new Event('input'));
      button.click();
    };
    const encoded=JSON.stringify(receipt,null,2);
    enter(encoded.replace('"archive_sha256":', '"archive_sha256":"'+'e'.repeat(64)+'","archive_sha256":'));
    expect(read).not.toHaveBeenCalled();
    expect(command.hidden).toBe(true);
    enter(JSON.stringify({...receipt,archive_sha256:'e'.repeat(64)}));
    await vi.waitFor(()=>expect(status.textContent).toContain('指纹不一致'));
    expect(command.hidden).toBe(true);
    expect(status.textContent).not.toContain('稿件.txt');
    enter(encoded);
    await vi.waitFor(()=>expect(command.hidden).toBe(false));
    expect(status.textContent).toContain('回执记录');
    expect(status.textContent).toContain('稿件.txt（101 字节）');
    expect(status.textContent).toContain('Bookfile.toml（234 字节）');
    expect(status.textContent).toContain('交付.epub（456 字节）');
    expect(command.value).toContain('--archive-sha256 '+pin);
    expect(command.value).not.toContain('交付.epub');
    expect(status.textContent).toContain('没有解包或恢复');
    expect(outbound).not.toHaveBeenCalled();
    input.value='';
    input.dispatchEvent(new Event('input'));
    expect(command.hidden).toBe(true);
    expect(status.textContent).toBe('');
  } finally {
    vi.unstubAllGlobals();
    document.body.innerHTML='';
  }
},30_000);

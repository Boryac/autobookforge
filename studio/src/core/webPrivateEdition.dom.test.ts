// @vitest-environment jsdom
/// <reference types="vite/client" />
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/private-edition.js?raw';

// This Vitest-only dynamic import keeps Node declarations out of Studio's browser types.
const { createHash, webcrypto } = await vi.importActual<{
  createHash: (algorithm: string) => { update: (value: string) => { digest: (format: 'hex') => string } };
  webcrypto: Crypto;
}>('node:crypto');

const input = (name: string) => document.querySelector<HTMLInputElement>('#' + name)!;
const button = (name: string) => document.querySelector<HTMLButtonElement>('#' + name)!;
const command = (name: string) => document.querySelector<HTMLTextAreaElement>('#' + name)!;
const status = (name: string) => document.querySelector<HTMLElement>('#' + name)!.textContent;
const utf8 = (value: string) => new TextEncoder().encode(value);
const pin = (value: string) => createHash('sha256').update(value).digest('hex');
const data = (name: string, contents: string) => {
  const bytes = utf8(contents);
  return { name, size: bytes.byteLength, arrayBuffer: vi.fn(async () => bytes.buffer) };
};
function setFile(name: string, file: {name:string;size:number;arrayBuffer:()=>Promise<ArrayBufferLike>}) {
  Object.defineProperty(input(name), 'files', { configurable:true, value:[file] });
  input(name).dispatchEvent(new Event('change'));
}
function setPin(name: string,value: string) {
  input(name).value = value;
  input(name).dispatchEvent(new Event('input'));
}
function createFiles() {
  setFile('privateSource', data("原稿 '$用户.txt", '原稿\r\n'));
  setFile('privateConfig', data('Bookfile.toml', '[book]\ntitle="private"'));
  setFile('privateEpub', data('交付.epub', 'chosen EPUB'));
}
let outbound: ReturnType<typeof vi.fn>;
let digest: ReturnType<typeof vi.fn>;

beforeEach(() => {
  const page = new DOMParser().parseFromString(html,'text/html');
  expect(page.querySelector('script[src="/web/private-edition.js"]')).not.toBeNull();
  document.body.innerHTML = page.body.innerHTML;
  outbound = vi.fn();
  digest = vi.fn((kind: string, buffer: ArrayBuffer) => webcrypto.subtle.digest(kind, buffer));
  vi.stubGlobal('fetch', outbound);
  vi.stubGlobal('crypto', {subtle:{digest}});
  new Function('document', script)(document);
});

afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML='';
});

it('uses exact local SHA-256 on the three selected bytes and emits path-free manual instructions only', async () => {
  createFiles();
  setPin('privateEpubPin',pin('chosen EPUB').toUpperCase());
  button('privatePrepareCreate').click();
  expect(button('privatePrepareRestore').disabled).toBe(true);
  await vi.waitFor(() => expect(command('privateCreateCommand').hidden).toBe(false));
  const shown = command('privateCreateCommand');
  expect(digest).toHaveBeenCalledTimes(3);
  expect(shown.readOnly).toBe(true);
  expect(shown.value).toContain('python tools/archive_private_edition.py create "$abfSource" "$abfConfig" "$abfEpub" "$abfZip"');
  expect(shown.value).toContain('--source-sha256 '+pin('原稿\r\n'));
  expect(shown.value).toContain('--configuration-sha256 '+pin('[book]\ntitle="private"'));
  expect(shown.value).toContain('--epub-sha256 '+pin('chosen EPUB'));
  expect(shown.value).not.toContain("原稿 '$用户.txt");
  expect(status('privateCreateStatus')).toContain("原稿 '$用户.txt");
  expect(status('privateCreateStatus')).not.toContain('[book]');
  expect(outbound).not.toHaveBeenCalled();

  setPin('privateEpubPin','0'.repeat(64));
  expect(shown.hidden).toBe(true);
  expect(shown.value).toBe('');
  button('privatePrepareCreate').click();
  await vi.waitFor(() => expect(status('privateCreateStatus')).toContain('指纹不一致'));
  expect(shown.hidden).toBe(true);
  expect(outbound).not.toHaveBeenCalled();
});

it('requires a separately saved matching archive pin and never treats a chosen ZIP as a receipt', async () => {
  const signed = data('private.zip','opaque archive bytes');
  setFile('privateArchive', signed);
  button('privatePrepareRestore').click();
  expect(command('privateRestoreCommand').hidden).toBe(true);
  expect(signed.arrayBuffer).not.toHaveBeenCalled();
  setPin('privateArchivePin','0'.repeat(64));
  button('privatePrepareRestore').click();
  await vi.waitFor(() => expect(status('privateRestoreStatus')).toContain('没有生成恢复命令'));
  expect(command('privateRestoreCommand').hidden).toBe(true);

  setPin('privateArchivePin',pin('opaque archive bytes'));
  button('privatePrepareRestore').click();
  await vi.waitFor(() => expect(command('privateRestoreCommand').hidden).toBe(false));
  const shown = command('privateRestoreCommand');
  expect(shown.value).toContain('Read-Host "不存在的新目录路径"');
  expect(shown.value).toContain('restore "$abfZip" "$abfTarget" --archive-sha256 '+pin('opaque archive bytes'));
  expect(shown.value).not.toContain('private.zip');
  expect(status('privateRestoreStatus')).toContain('没有解包或恢复');
  setFile('privateArchive',data('changed.zip','new'));
  expect(shown.value).toBe('');
  expect(shown.hidden).toBe(true);
  expect(outbound).not.toHaveBeenCalled();
});

it('holds an over-limit file before reading and discards an async digest for stale selections', async () => {
  createFiles();
  const large = data('large.txt','not actually read');
  setFile('privateSource', {...large,size:4*1024*1024+1});
  button('privatePrepareCreate').click();
  expect(large.arrayBuffer).not.toHaveBeenCalled();
  expect(digest).not.toHaveBeenCalled();

  let finish!: (buffer:ArrayBufferLike) => void;
  const pending = new Promise<ArrayBufferLike>(resolve => { finish=resolve; });
  setFile('privateSource', { name:'old.txt', size:3, arrayBuffer:() => pending });
  button('privatePrepareCreate').click();
  setFile('privateSource',data('now.txt','new'));
  finish(utf8('old').buffer);
  await vi.waitFor(() => expect(button('privatePrepareCreate').disabled).toBe(false));
  expect(command('privateCreateCommand').value).toBe('');
  expect(command('privateCreateCommand').hidden).toBe(true);
  expect(status('privateCreateStatus')).toBe('');
  expect(outbound).not.toHaveBeenCalled();
});

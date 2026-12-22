// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

const book = (title: string): BookAst =>
  ({ title, source_kind: 'txt', total_blocks: 1, word_count: 2, chapters: [
    { id: 'chapter-1', title: 'One', word_count: 2, blocks: [{ kind: 'paragraph', text: 'This belongs to the AST only.' }] },
  ] });
const sourcePath = 'C:\\Books\\rough.txt', cleanedPath = 'C:\\Different\\abf-cleaned-copy.txt';
const originalRaw = new TextEncoder().encode('Text from the actual selected file.\r\n上一章 | 目录 | 下一章\r\nEnd.\r\n').buffer;
const cleanedText = 'Text from the actual selected file.\r\nEnd.\r\n';

it('stages explicit TXT, separately hashes selected file bytes, and only opens a cleaned copy after author import confirmation', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });
  const ingest = vi.spyOn(api, 'ingestBook').mockImplementation(async path =>
    book(path === cleanedPath ? 'Reviewed cleaned book' : 'Parsed original'));
  const createURL = Object.getOwnPropertyDescriptor(URL, 'createObjectURL'), revokeURL = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  const blobs: Blob[] = [];
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => { blobs.push(blob); return 'blob:cleaning'; } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const downloads: string[] = [];
  const clickDownload = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    downloads.push(this.download);
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return createElement('div', null,
      createElement('button', { id: 'seed', onClick: () => {
        store.setMode('studio'); store.loadAst(book('Current manuscript'));
      } }, 'Seed'),
      store.mode === 'studio' ? createElement(StudioMode) : null,
      createElement('output', { id: 'current' }, store.ast?.title));
  }
  const button = (label: string, scope: ParentNode = host) => [...scope.querySelectorAll('button')].find(node => node.textContent === label)!;
  const stage = () => host.querySelector('[aria-label="TXT 导入预览"]');
  const current = () => host.querySelector('#current')?.textContent;
  async function path(value: string) {
    const field = host.querySelector<HTMLInputElement>('form input[type=text]')!;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    await act(async () => { set.call(field, value); field.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  try {
    await act(async () => root.render(createElement(StudioProvider, { children: createElement(Harness) })));
    await act(async () => host.querySelector<HTMLButtonElement>('#seed')!.click());
    await act(async () => button('更换稿件').click());
    await path(sourcePath);
    await act(async () => host.querySelector<HTMLButtonElement>('form button[type=submit]')!.click());
    expect(stage()?.textContent).toContain('Parsed original');
    expect(current()).toBe('Current manuscript');
    await act(async () => button('核对原始 TXT 后清洗').click());
    const file = host.querySelector<HTMLInputElement>('[name=cleaning-source]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'rough.txt', size: originalRaw.byteLength, arrayBuffer: async () => originalRaw }] });
    await act(async () => file.dispatchEvent(new Event('change', { bubbles: true })));
    expect(host.querySelector<HTMLTextAreaElement>('[name=cleaning-result]')?.value).toContain('Text from the actual selected file.');
    expect(host.querySelector<HTMLTextAreaElement>('[name=cleaning-result]')?.value).not.toContain('AST only');
    expect(ingest).toHaveBeenCalledTimes(1);
    await act(async () => button('接受其余候选').click());
    await act(async () => button('应用已接受项到工作副本').click());
    expect(host.querySelector<HTMLButtonElement>('[name=cleaning-export-copy]')?.disabled).toBe(true);
    expect(downloads).toHaveLength(0);
    await act(async () => host.querySelector<HTMLInputElement>('[name=cleaning-export-consent]')!.click());
    await act(async () => host.querySelector<HTMLButtonElement>('[name=cleaning-export-copy]')!.click());
    expect(downloads).toEqual(['abf-cleaned-copy.txt']);
    const exported = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result)); reader.onerror = reject;
      reader.readAsText(blobs[0]);
    });
    expect(exported).toBe(cleanedText);
    expect(current()).toBe('Current manuscript');
    expect(ingest).toHaveBeenCalledTimes(1);
    await path(cleanedPath);
    expect(stage()).toBeNull();
    await act(async () => host.querySelector<HTMLButtonElement>('form button[type=submit]')!.click());
    expect(stage()?.textContent).toContain('Reviewed cleaned book');
    expect(current()).toBe('Current manuscript');
    await act(async () => button('应用已预览书稿', stage()!).click());
    expect(current()).toBe('Reviewed cleaned book');
    expect(ingest.mock.calls.map(([arg]) => arg)).toEqual([sourcePath, cleanedPath]);
  } finally {
    await act(async () => root.unmount());
    host.remove(); ingest.mockRestore(); clickDownload.mockRestore();
    if (createURL) Object.defineProperty(URL, 'createObjectURL', createURL); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revokeURL) Object.defineProperty(URL, 'revokeObjectURL', revokeURL); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    vi.unstubAllGlobals();
  }
});

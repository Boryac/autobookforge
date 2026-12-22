// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioChapterOpeners } from '../components/StudioChapterOpeners';
import type { BookAst } from '../types';
// @ts-ignore Vitest provides Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';

vi.mock('../state/store', () => ({ useStudio: () => ({ busy: false, dirty: false, importOrigin: 'desktop-local', captureStudioBuild: () => () => true }) }));
const titles = ['第一章 河岸', '第二章 渡口'];
const body = ['河岸只有一条记录。', '船在渡口停泊。'];
const ast: BookAst = { title: '样本', source_kind: 'txt', word_count: 0, total_blocks: 4,
  chapters: titles.map((title, index) => ({ id: String(index), title, word_count: 0,
    blocks: [{ kind: 'heading', text: title }, { kind: 'paragraph', text: body[index] }] })) };
const png = (data: string) => Uint8Array.from(atob(data), ch => ch.charCodeAt(0)).buffer;
const first = png('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGMQETkBAAEwAPE9PM16AAAAAElFTkSuQmCC');
const second = png('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4IXICAANMAaXDvxCCAAAAAElFTkSuQmCC');
const sha = (raw: ArrayBuffer) => createHash('sha256').update(new Uint8Array(raw)).digest('hex');

it('builds exact chapter opener and paragraph figure, explicit index subset, and invalidates approval on selection change', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer | Uint8Array) =>
    Uint8Array.from(createHash('sha256').update(ArrayBuffer.isView(bytes) ? bytes : new Uint8Array(bytes)).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const before = Object.getOwnPropertyDescriptor(URL, 'createObjectURL'), rev = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  const blobs: Blob[] = [];
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => { blobs.push(blob); return 'blob:fig'; } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const downloads: string[] = [];
  const anchor = vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function (this: HTMLAnchorElement) { downloads.push(this.download); });
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
  const get = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name=' + name + ']')!;
  const utf8 = (text: string) => new TextEncoder().encode(text).buffer;
  async function pick(input: HTMLInputElement, name: string, raw: ArrayBuffer) {
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name, size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => input.dispatchEvent(new Event('change', { bubbles: true })));
  }
  async function enter(name: string, value: string) {
    const input = get<HTMLInputElement>(name), set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    await act(() => { set.call(input, value); input.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  async function select(name: string, value: string) {
    const input = get<HTMLSelectElement>(name);
    await act(() => { input.value = value; input.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  async function read(blob: Blob) {
    return new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result)); reader.onerror = reject; reader.readAsText(blob);
    });
  }
  try {
    await act(() => root.render(h(StudioChapterOpeners, { ast })));
    await act(() => button('准备插图清单与目录').click());
    const source = utf8(ast.chapters.flatMap(ch => ch.blocks.map(block => block.text)).join('\r\n\r\n'));
    await pick(host.querySelector('input[type=file]')!, 'source.txt', source);
    await pick(get('figure-collection-image'), 'first.png', first);
    await enter('figure-collection-alt', '河图原文'); await enter('figure-collection-caption', '河图图注');
    await act(() => button('确认加入选图').click());
    expect(get('figure-index-0')).toBeNull();
    await act(async () => get<HTMLInputElement>('figure-collection-consent').click());
    expect(get<HTMLTextAreaElement>('figure-collection-command').value).not.toContain('--figure-index');
    await select('figure-collection-chapter', '1'); await select('figure-collection-placement', 'after');
    await pick(get('figure-collection-image'), 'second.png', second);
    await enter('figure-collection-alt', '渡口图'); await enter('figure-collection-caption', '渡口图注');
    expect(button('确认加入选图').disabled).toBe(true);
    await enter('figure-collection-anchor', '1');
    await act(() => button('确认加入选图').click());
    expect(get<HTMLInputElement>('figure-index-0').checked).toBe(false);
    expect(get('figure-collection-command')).toBeNull();
    await act(() => get<HTMLInputElement>('figure-index-1').click());
    await act(async () => get<HTMLInputElement>('figure-collection-consent').click());
    const command = get<HTMLTextAreaElement>('figure-collection-command').value;
    expect(command).toContain("--figure-index './figure-index.json'");
    for (const hash of [sha(source), sha(first), sha(second)]) expect(command).toContain(hash);
    await act(() => button('下载插图清单 JSON').click()); await act(() => button('下载插图目录 JSON').click());
    const all = await read(blobs[0]), subset = await read(blobs[1]);
    expect(downloads).toEqual(['chapter-openers.json','figure-index.json']);
    expect(JSON.parse(all).figures[1].after_paragraph).toBe(body[1]);
    expect(JSON.parse(subset).entries).toEqual([{ chapter_index: 1, png_sha256: sha(second), alt: '渡口图', caption: '渡口图注' }]);
    expect(command).toContain(sha(utf8(all))); expect(command).toContain(sha(utf8(subset)));
    await act(() => get<HTMLInputElement>('figure-index-0').click());
    expect(get('figure-collection-command')).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); anchor.mockRestore();
    if (before) Object.defineProperty(URL,'createObjectURL',before); else Reflect.deleteProperty(URL,'createObjectURL');
    if (rev) Object.defineProperty(URL,'revokeObjectURL',rev); else Reflect.deleteProperty(URL,'revokeObjectURL');
    vi.unstubAllGlobals();
  }
});

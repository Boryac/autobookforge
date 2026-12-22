// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioAuthoredBibliography } from '../components/StudioAuthoredBibliography';
import type { BookAst } from '../types';
import { bibliographyCitation } from './authoredBibliographyManifest';
import { buildBibliographyPowerShell } from './authoredPythonHandoff';
// @ts-ignore Vitest supplies Node crypto; production uses Web Crypto.
import { createHash } from 'node:crypto';

it('refuses duplicated anchors and overlapping duplicate markers', () => {
  expect(bibliographyCitation([['duplicate [A]', 'duplicate [A]']], '[A]', 0, 0)).toBeNull();
  expect(bibliographyCitation([['aaa']], 'aa', 0, 0)).toBeNull();
  expect(bibliographyCitation([['stable [A]'], ['stable [A]']], '[A]', 1, 0)).toEqual({ chapter_index: 1, paragraph: 'stable [A]' });
  const pin = 'ab'.repeat(32);
  expect(buildBibliographyPowerShell('../source.txt', pin, pin, 'referencefolio')).toBeNull();
  expect(buildBibliographyPowerShell('source.txt', pin, 'invalid', 'citationcabinet')).toBeNull();
});

vi.mock('../state/store', () => ({ useStudio: () => ({ busy: false, dirty: false,
  importOrigin: 'desktop-local', captureStudioBuild: () => () => true }) }));
const lines = [['第一章 档案', '巡查簿[甲]记录了现场。'], ['第二章 复核', '目录[甲]复核了现场。']];
const ast: BookAst = { title: '试编', source_kind: 'txt', total_blocks: 4, word_count: 0,
  chapters: lines.map(([title, text], i) => ({ title, id: String(i), word_count: 0,
    blocks: [{ kind: 'heading', text: title }, { kind: 'paragraph', text }] })),
};
it('keeps the two author-selected chapter references and exports only the confirmed exact manifest', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer | Uint8Array) =>
    Uint8Array.from(createHash('sha256').update(ArrayBuffer.isView(bytes) ? bytes : new Uint8Array(bytes)).digest()).buffer } });
  const node = document.body.appendChild(document.createElement('div')), root = createRoot(node);
  const before = Object.getOwnPropertyDescriptor(URL, 'createObjectURL'), revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  let blob: Blob | undefined;
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (payload: Blob) => { blob = payload; return 'blob:bib'; } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('bibliography.json');
  });
  const button = (name: string) => [...node.querySelectorAll('button')].find(item => item.textContent === name)!;
  async function verify(content: string) {
    const input = node.querySelector('input[type=file]')!, raw = new TextEncoder().encode(content).buffer;
    Object.defineProperty(input,'files',{ configurable:true,value:[{name:'book.txt',size:raw.byteLength,arrayBuffer:async()=>raw}] });
    await act(async () => { input.dispatchEvent(new Event('change',{bubbles:true})); });
  }
  async function fill(index: number, value: string) {
    const input = node.querySelectorAll<HTMLInputElement>('input:not([type=file])')[index];
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!;
    await act(async () => { set.call(input,value); input.dispatchEvent(new Event('input',{bubbles:true})); });
  }
  try {
    await act(async () => root.render(h(StudioAuthoredBibliography,{ ast })));
    await act(async () => button('准备参考文献清单').click());
    await verify(lines[0].join('\n\n'));
    expect(node.textContent).toContain('请选择与当前章节和原段一致');
    await verify(lines.flat().join('\n\n'));
    await fill(0,'[甲]'); await fill(1,'作者原引文记录。'); await fill(2,'1');
    await act(async () => button('添加此段引文').click());
    await act(async () => { const select = node.querySelector('select')!; select.value='1'; select.dispatchEvent(new Event('change',{bubbles:true})); });
    await fill(2,'1');
    await act(async () => button('添加此段引文').click());
    await act(async () => button('确认此条文献').click());
    expect(node.querySelector('[aria-label="参考文献清单预览"]')?.textContent).toContain(lines[1][1]);
    expect(anchor).not.toHaveBeenCalled();
    await act(async () => button('保存参考文献清单 JSON').click());
    const text = await new Promise<string>((resolve,reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result)); reader.onerror = reject; reader.readAsText(blob!);
    });
    expect(JSON.parse(text)).toEqual({schema:'autobookforge.authored-bibliography.v1',
      entries:[{marker:'[甲]',reference:'作者原引文记录。',citations:[
        {chapter_index:0,paragraph:lines[0][1]},{chapter_index:1,paragraph:lines[1][1]},
      ]}],
    });
    const command = () => node.querySelector<HTMLTextAreaElement>('[name=bibliography-command]');
    const consent = () => node.querySelector<HTMLInputElement>('[name=bibliography-consent]')!;
    const style = node.querySelector<HTMLSelectElement>('[name=bibliography-style]')!;
    expect(style.value).toBe('literary');
    expect(command()).toBeNull();
    await act(async () => consent().click());
    expect(command()!.value).toContain("--authored-bibliography './bibliography.json' --style literary");
    expect(command()!.value).toContain(createHash('sha256').update(lines.flat().join('\n\n')).digest('hex'));
    expect(command()!.value).toContain(createHash('sha256').update(text).digest('hex'));
    for (const value of ['referencefolio', 'citationcabinet']) {
      await act(() => { style.value = value; style.dispatchEvent(new Event('change', { bubbles: true })); });
      expect(command()).toBeNull();
      expect(consent().checked).toBe(false);
      await act(async () => consent().click());
      expect(command()!.value).toContain('--style ' + value);
      expect(command()!.value).toContain('./abf-bibliography-' + value + '-preview');
    }
    await fill(0,'[Other]');
    expect(command()).toBeNull();
    await verify('变动');
    expect(node.querySelector('[aria-label="参考文献清单预览"]')).toBeNull();
  } finally {
    await act(async () => root.unmount()); node.remove(); anchor.mockRestore();
    if (before) Object.defineProperty(URL,'createObjectURL',before); else Reflect.deleteProperty(URL,'createObjectURL');
    if (revoke) Object.defineProperty(URL,'revokeObjectURL',revoke); else Reflect.deleteProperty(URL,'revokeObjectURL');
    vi.unstubAllGlobals();
  }
});

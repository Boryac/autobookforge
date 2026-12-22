// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { prepareEpigraphManifest } from './authoredEpigraphManifest';

const rows = ['山明　水净，夜有微光。', '手稿署名：小林', '未纳入引语的原文正文。'];
const fixture: BookAst = { title: 'Authored epigraph', source_kind: 'txt', total_blocks: rows.length, word_count: 0,
  chapters: [{ id: 'one', title: 'Current chapter', word_count: 0,
    blocks: rows.map(text => ({ kind: 'paragraph', text })) }],
};

it('only accepts the distinct unique opening pair and an existing subsequent body row', () => {
  expect(prepareEpigraphManifest(rows)).toEqual({ chapter_index: 0, quote: rows[0], attribution: rows[1] });
  expect(prepareEpigraphManifest(rows.slice(0, 2))).toBeNull();
  expect(prepareEpigraphManifest([...rows, ...rows])).toBeNull();
  expect(prepareEpigraphManifest(['Q', 'Q', 'Body'])).toBeNull();
  expect(prepareEpigraphManifest(['𠮷'.repeat(641), '署名', 'Body'])).toBeNull();
  expect(prepareEpigraphManifest(['Q', '𠮷'.repeat(161), 'Body'])).toBeNull();
  expect(prepareEpigraphManifest(['Q\u2028Q', '署名', 'Body'])).toBeNull();
});

it('downloads only exact verified the original opening quote and attribution after explicit preview and withholds the stale result', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:epigraph-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('epigraph.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(fixture, 'desktop-local') }),
      h('button', { id: 'edit', onClick: () => store.updateBlockText('one', 2, 'New text') }),
      h('output', { id: 'current' }, JSON.stringify(store.ast)), h(StudioMode));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  const panel = () => host.querySelector('[aria-label="作者旁注清单"]')!;
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('制作作者旁注清单')!.click());
    await act(() => panel().querySelector<HTMLInputElement>('input[type="radio"][value="epigraph"]')!.click());
    expect(panel().querySelector('[aria-label="选择章前引语原文"]')).toBeNull();
    const raw = new TextEncoder().encode(rows.join('\r\n\r\n')).buffer;
    const file = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'input.txt', size: 256, arrayBuffer: async () => raw }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(panel().querySelector('[aria-label="章前引语清单预览"]')).toBeNull();
    expect(button('下载章前引语清单 JSON')).toBeUndefined();
    await act(() => button('核对章首两行并预览')!.click());
    const preview = panel().querySelector('[aria-label="章前引语清单预览"]')!;
    expect(preview.textContent).toContain('Current chapter');
    expect(preview.querySelector('blockquote')?.textContent).toBe(rows[0]);
    expect(preview.querySelector('figcaption')?.textContent).toBe(rows[1]);
    expect(preview.textContent).not.toContain(rows[2]);
    const previewJson = JSON.parse(preview.querySelector('pre')!.textContent!);
    expect(anchor).not.toHaveBeenCalled();
    const download = button('下载章前引语清单 JSON')!;
    expect(panel().querySelector('textarea')).toBeNull();
    await act(() => download.click());
    const command = panel().querySelector<HTMLTextAreaElement>('textarea')!.value;
    expect(command).toContain("--authored-epigraph './epigraph.json'");
    expect(command).not.toContain(rows[0]);
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ chapter_index: 0, quote: rows[0], attribution: rows[1] });
    expect(JSON.parse(json)).toEqual(previewJson);
    expect(host.querySelector('#current')!.textContent).toBe(original);
    await act(() => host.querySelector<HTMLButtonElement>('#edit')!.click());
    expect(panel()).toBeNull();
    expect(anchor).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount()); host.remove(); anchor.mockRestore();
    if (create) Object.defineProperty(URL, 'createObjectURL', create); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revoke) Object.defineProperty(URL, 'revokeObjectURL', revoke); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { prepareSystemPanelManifest } from './authoredSystemPanelManifest';

const first = ['她翻开旧纸。', '这是另一章正文。'];
const second = ['她说：“【系统】不是我刚才的对话。”', '【系统】观察记录', '状态：照明已恢复。', '信标：东门 & 北窗。', '他转身走开。'];
const makeChapter = (id: string, title: string, lines: string[]): BookAst['chapters'][number] => ({
  id, title, word_count: 0, blocks: [{ kind: 'heading', level: 2, text: title },
    ...lines.map(text => ({ kind: 'paragraph' as const, text }))],
});
const fixture: BookAst = { title: 'Authored panel', source_kind: 'txt', total_blocks: first.length + second.length + 2,
  word_count: 0, chapters: [makeChapter('one', '第一章 明灯', first), makeChapter('two', '第二章 屋外', second)] };
const original = [fixture.chapters[0].title, ...first, fixture.chapters[1].title, ...second];
const raw = (lines: readonly string[]) => new TextEncoder().encode(lines.join('\r\n\r\n')).buffer;

it('requires original visible title + 1–8 exact rows, unique locally and globally within all native caps', () => {
  expect(prepareSystemPanelManifest(second, original, 1, fixture.chapters[1].title, 1, 2)).toEqual({
    chapter_index: 1, chapter_title: fixture.chapters[1].title, title: second[1], rows: second.slice(2, 4),
  });
  expect(prepareSystemPanelManifest(second, [...original, ...second], 1, '第二章 屋外', 1, 2)).toBeNull();
  expect(prepareSystemPanelManifest([...second, ...second], original, 1, '第二章 屋外', 1, 2)).toBeNull();
  expect(prepareSystemPanelManifest(second, original, 1, '第二章 屋外', 1, 0)).toBeNull();
  expect(prepareSystemPanelManifest(second, original, -1, '第二章 屋外', 1, 2)).toBeNull();
  expect(prepareSystemPanelManifest(['T', '𠮷'.repeat(321)], ['T', '𠮷'.repeat(321)], 1, '章', 0, 1)).toBeNull();
  const eight = ['T', ...Array.from({ length: 8 }, (_, index) => '行' + index)];
  expect(prepareSystemPanelManifest(eight, eight, 0, '章', 0, 8)?.rows).toHaveLength(8);
  expect(prepareSystemPanelManifest([...eight, '最后一行'], [...eight, '最后一行'], 0, '章', 0, 9)).toBeNull();
});

it('works in the exact explicitly selected later headed chapter, checks the complete original and downloads only authored rows', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let blob: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (value: Blob) => {
    blob = value; return 'blob:system-panel';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('system-panel.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(fixture, 'desktop-local') }),
      h('output', { id: 'current' }, JSON.stringify(store.ast)), h(StudioMode));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  const panel = () => host.querySelector('[aria-label="作者旁注清单"]')!;
  async function choose(lines: readonly string[]) {
    const input = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
    const bytes = raw(lines);
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name: 'story.txt', size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => { input.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  function select(index: number, value: string) {
    const node = panel().querySelectorAll('select')[index];
    node.value = value;
    node.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const unchanged = host.querySelector('#current')!.textContent;
    await act(() => host.querySelectorAll<HTMLButtonElement>('.abf-tree-title')[1].click());
    await act(() => button('制作系统面板清单')!.click());
    await choose(second);
    expect(panel().textContent).toContain('未生成面板清单');
    await choose(original);
    await act(() => select(0, '1'));
    expect(button('下载系统面板清单 JSON')).toBeUndefined();
    await act(() => select(1, '2'));
    const preview = panel().querySelector('[aria-label="系统面板清单预览"]')!;
    expect(preview.textContent).toContain('第二章 屋外 · 1');
    expect(preview.textContent).toContain(second[3]);
    expect(preview.textContent).not.toContain(second[0]);
    expect(anchor).not.toHaveBeenCalled();
    await act(() => button('下载系统面板清单 JSON')!.click());
    const output = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(blob!);
    });
    expect(JSON.parse(output)).toEqual({ chapter_index: 1, chapter_title: '第二章 屋外', title: second[1], rows: second.slice(2, 4) });
    expect(panel().querySelector<HTMLTextAreaElement>('textarea')?.value).toContain("--authored-system-panel './system-panel.json'");
    expect(host.querySelector('#current')!.textContent).toBe(unchanged);
    await act(() => host.querySelectorAll<HTMLButtonElement>('.abf-tree-title')[0].click());
    expect(button('下载系统面板清单 JSON')).toBeUndefined();
    expect(anchor).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount()); host.remove(); anchor.mockRestore();
    if (create) Object.defineProperty(URL, 'createObjectURL', create); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revoke) Object.defineProperty(URL, 'revokeObjectURL', revoke); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { prepareInterviewManifest } from './authoredInterviewManifest';

const rows = ['Before', '第一问', '答案第一行。', '答案第二行。', '第二问', '另一答案。', 'After'];
const fixture: BookAst = { title: 'Authored interview', source_kind: 'txt', total_blocks: rows.length, word_count: 0,
  chapters: [{ id: 'one', title: 'Current chapter', word_count: 0,
    blocks: rows.map(text => ({ kind: 'paragraph', text })) }],
};

it('rejects duplicate windows/questions and partial or over-limit answers without rewriting text', () => {
  expect(prepareInterviewManifest(rows, 1, [2, 1])?.exchanges[0].answer).toEqual(rows.slice(2, 4));
  expect(prepareInterviewManifest([...rows, ...rows], 1, [2, 1])).toBeNull();
  expect(prepareInterviewManifest(['Q', 'A', 'Q', 'B'], 0, [1, 1])).toBeNull();
  expect(prepareInterviewManifest(['Q', 'A', 'R'], 0, [1, 1])).toBeNull();
  expect(prepareInterviewManifest(['Q', 'A', 'R', '𠮷'.repeat(801)], 0, [1, 1])).toBeNull();
  expect(prepareInterviewManifest(rows, 1, [0, 1])).toBeNull();
  const large = ['Q1', 'Q2', 'Q3', 'Q4'].flatMap(q => [q, ...Array(3).fill('𠮷'.repeat(800))]);
  expect(prepareInterviewManifest(large, 0, [3, 3, 3, 3])).toBeNull();
});

it('downloads only exact verified interview rows with all author-chosen answer boundaries and withholds the stale result', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:interview-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('interview.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(fixture, 'desktop-local') }),
      h('button', { id: 'edit', onClick: () => store.updateBlockText('one', 2, 'New text') }),
      h('output', { id: 'current' }, JSON.stringify(store.ast)), h(StudioMode));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
  const panel = () => host.querySelector('[aria-label="作者旁注清单"]')!;
  const choice = () => panel().querySelector('[aria-label="选择访谈原文"]')!;
  function select(index: number, value: string) {
    const control = choice().querySelectorAll('select')[index];
    control.value = value; control.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('制作作者旁注清单').click());
    await act(() => panel().querySelector<HTMLInputElement>('input[type="radio"][value="interview"]')!.click());
    expect(panel().querySelector('[aria-label="选择访谈原文"]')).toBeNull();
    const raw = new TextEncoder().encode(rows.join('\r\n\r\n')).buffer;
    const file = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'input.txt', size: 256, arrayBuffer: async () => raw }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(() => select(0, '1'));
    await act(() => select(1, '2'));
    expect(panel().querySelector('[aria-label="访谈清单预览"]')).toBeNull();
    await act(() => select(2, '2'));
    expect(choice().textContent).toContain('第 2 题（第 5 行）：第二问');
    await act(() => select(3, '1'));
    const preview = panel().querySelector('[aria-label="访谈清单预览"]')!;
    expect(preview.textContent).toContain('Current chapter');
    expect([...preview.querySelectorAll('dd p')].map(node => node.textContent)).toEqual([rows[2], rows[3], rows[5]]);
    expect(choice().textContent).toContain('父清单 design.json');
    expect(anchor).not.toHaveBeenCalled();
    const download = button('下载访谈子清单 JSON');
    await act(() => download.click());
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ chapter_index: 0, exchanges: [
      { question: rows[1], answer: rows.slice(2, 4) }, { question: rows[4], answer: [rows[5]] },
    ] });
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

// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { prepareChatManifest, selectStudioChatTurns } from './authoredChatManifest';

const rows = ['Before', '小林', '桥边的灯又亮了。', '小雨', '我来接你。', 'After'];
const fixture: BookAst = { title: 'Two sourced turns', source_kind: 'txt', total_blocks: rows.length, word_count: 0,
  chapters: [{ id: 'one', title: 'Current chapter', word_count: 0,
    blocks: rows.map(text => ({ kind: 'paragraph', text })) }],
};

it('validates contiguous unique exact rows and independently requires all sides within the byte cap', () => {
  const turns = selectStudioChatTurns(rows, 1, 2)!;
  expect(turns).toEqual([{ speaker: rows[1], message: rows[2] }, { speaker: rows[3], message: rows[4] }]);
  expect(selectStudioChatTurns([...rows, ...rows], 1, 2)).toBeNull();
  expect(selectStudioChatTurns(rows, 1, 1)).toBeNull();
  expect(selectStudioChatTurns(rows, 1, 9)).toBeNull();
  expect(selectStudioChatTurns(['林'.repeat(49), rows[2], rows[3], rows[4]], 0, 2)).toBeNull();
  expect(prepareChatManifest(turns, ['left', ''])).toBeNull();
  const large = Array.from({ length: 8 }, (_, index) => [String(index), '𠮷'.repeat(640)]).flat();
  expect(prepareChatManifest(selectStudioChatTurns(large, 0, 8)!, Array(8).fill('left'))).toBeNull();
});

it('downloads only exact verified chat rows with author-chosen sides and withholds the stale result', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:chat-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('chat.json');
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
  const choice = () => panel().querySelector('[aria-label="选择对话原文"]')!;
  function select(index: number, value: string) {
    const control = choice().querySelectorAll('select')[index];
    control.value = value; control.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('制作作者旁注清单').click());
    await act(() => panel().querySelector<HTMLInputElement>('input[type="radio"][value="chat"]')!.click());
    expect(panel().querySelector('[aria-label="选择对话原文"]')).toBeNull();
    const raw = new TextEncoder().encode(rows.join('\r\n\r\n')).buffer;
    const file = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'input.txt', size: 256, arrayBuffer: async () => raw }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(() => select(0, '1'));
    await act(() => select(1, '2'));
    const preview = panel().querySelector('[aria-label="对话清单预览"]')!;
    expect([...preview.querySelectorAll('dd')].map(node => node.textContent)).toEqual(rows.slice(1, 5));
    const download = button('下载对话清单 JSON');
    expect(download.disabled).toBe(true);
    await act(() => select(2, 'right'));
    expect(download.disabled).toBe(true);
    await act(() => select(3, 'left'));
    expect(download.disabled).toBe(false);
    expect(anchor).not.toHaveBeenCalled();
    await act(() => download.click());
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ chapter_index: 0, turns: [
      { speaker: rows[1], message: rows[2], side: 'right' }, { speaker: rows[3], message: rows[4], side: 'left' },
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

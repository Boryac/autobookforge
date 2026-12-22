// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { prepareTimelineManifest } from './authoredTimelineManifest';

const rows = ['Before', '原稿里的时间线', '二〇二〇年', '后到先写。', '二〇一八年', '先到后写。', 'After'];
const fixture: BookAst = { title: 'Authored timeline', source_kind: 'txt', total_blocks: rows.length, word_count: 0,
  chapters: [{ id: 'one', title: 'Current chapter', word_count: 0,
    blocks: rows.map(text => ({ kind: 'paragraph', text })) }],
};

it('retains exact row sequence and rejects duplicate, malformed, over-limit, and partial windows', () => {
  expect(prepareTimelineManifest(rows, 1, 2)?.events.map(event => event.date_label)).toEqual([rows[2], rows[4]]);
  expect(prepareTimelineManifest([...rows, ...rows], 1, 2)).toBeNull();
  expect(prepareTimelineManifest(['T', '晚些', 'A', '晚些', 'B'], 0, 2)?.events.length).toBe(2);
  expect(prepareTimelineManifest(['T', 'd'.repeat(65), 'A', '晚些', 'B'], 0, 2)).toBeNull();
  expect(prepareTimelineManifest(['T', 'Earlier', 'A', 'Later', '𠮷'.repeat(321)], 0, 2)).toBeNull();
  expect(prepareTimelineManifest(['T', 'Earlier', 'A', 'Later'], 0, 2)).toBeNull();
  expect(prepareTimelineManifest(rows, 1, 1)).toBeNull();
  expect(prepareTimelineManifest(rows, 1, 9)).toBeNull();
});

it('downloads only exact verified timeline rows without sorting or metadata inference and withholds the stale result', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:timeline-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('timeline.json');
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
  const choice = () => panel().querySelector('[aria-label="选择时间线原文"]')!;
  function select(index: number, value: string) {
    const control = choice().querySelectorAll('select')[index];
    control.value = value; control.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('制作作者旁注清单').click());
    await act(() => panel().querySelector<HTMLInputElement>('input[type="radio"][value="timeline"]')!.click());
    expect(panel().querySelector('[aria-label="选择时间线原文"]')).toBeNull();
    const raw = new TextEncoder().encode(rows.join('\r\n\r\n')).buffer;
    const file = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'input.txt', size: 256, arrayBuffer: async () => raw }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(() => select(0, '1'));
    await act(() => select(1, '2'));
    const preview = panel().querySelector('[aria-label="时间线清单预览"]')!;
    expect(preview.textContent).toContain(rows[1]);
    expect(preview.textContent).toContain('Current chapter');
    expect([...preview.querySelectorAll('li dd')].map(node => node.textContent)).toEqual(rows.slice(2, 6));
    expect(anchor).not.toHaveBeenCalled();
    const download = button('下载时间线清单 JSON');
    await act(() => download.click());
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ chapter_index: 0, title: rows[1], events: [
      { date_label: rows[2], event: rows[3] }, { date_label: rows[4], event: rows[5] },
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

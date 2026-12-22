// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { prepareReferenceTableManifest } from './authoredReferenceTableManifest';

const cell = 'CatalogIdentifier'.repeat(10).slice(0, 160);
const rows = ['Before', '原稿里的资料表', '原名 | 编号', '纸张 | ' + cell, '版样 | 7', 'After'];
const fixture: BookAst = { title: 'Authored reference table', source_kind: 'txt', total_blocks: rows.length, word_count: 0,
  chapters: [{ id: 'one', title: 'Current chapter', word_count: 0,
    blocks: rows.map(text => ({ kind: 'paragraph', text })) }],
};

it('requires one to eight exact two-cell rows, rejects extra delimiters, duplicate blocks and size drift', () => {
  expect(prepareReferenceTableManifest(rows, 1, 1)?.rows).toEqual([['纸张', cell]]);
  const eight = ['T', 'A | B', ...Array.from({ length: 8 }, (_, index) => 'row' + index + ' | data')];
  expect(prepareReferenceTableManifest(eight, 0, 8)?.rows).toHaveLength(8);
  expect(prepareReferenceTableManifest([...rows, ...rows], 1, 2)).toBeNull();
  expect(prepareReferenceTableManifest(['T', 'A|B', 'X | Y'], 0, 1)).toBeNull();
  expect(prepareReferenceTableManifest(['T', 'A  | B', 'X | Y'], 0, 1)).toBeNull();
  expect(prepareReferenceTableManifest(['T', 'A | B', 'X | Y|Z'], 0, 1)).toBeNull();
  expect(prepareReferenceTableManifest(['T', 'A | B', 'X | Y | Z'], 0, 1)).toBeNull();
  expect(prepareReferenceTableManifest(['T', 'A | B', 'X | ' + cell + 'a'], 0, 1)).toBeNull();
  expect(prepareReferenceTableManifest(['T', '𠮷'.repeat(65) + ' | B', 'X | Y'], 0, 1)).toBeNull();
  expect(prepareReferenceTableManifest(eight, 0, 0)).toBeNull();
  expect(prepareReferenceTableManifest([...eight, 'extra | row'], 0, 9)).toBeNull();
});

it('downloads only exact verified reference-table cells without copying normalized or inferred content and withholds the stale result', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:table-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('reference-table.json');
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
  const choice = () => panel().querySelector('[aria-label="选择参考表原文"]')!;
  function select(index: number, value: string) {
    const control = choice().querySelectorAll('select')[index];
    control.value = value; control.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('制作作者旁注清单').click());
    await act(() => panel().querySelector<HTMLInputElement>('input[type="radio"][value="reference-table"]')!.click());
    expect(panel().querySelector('[aria-label="选择参考表原文"]')).toBeNull();
    const raw = new TextEncoder().encode(rows.join('\r\n\r\n')).buffer;
    const file = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'input.txt', size: 256, arrayBuffer: async () => raw }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(() => select(0, '1'));
    await act(() => select(1, '2'));
    const preview = panel().querySelector('[aria-label="参考表清单预览"]')!;
    expect(preview.querySelector('caption')?.textContent).toBe(rows[1]);
    expect(preview.textContent).toContain('Current chapter');
    expect([...preview.querySelectorAll('tbody td')].map(node => node.textContent)).toEqual([cell, '7']);
    const previewJson = JSON.parse(preview.querySelector('pre')!.textContent!);
    expect(anchor).not.toHaveBeenCalled();
    const download = button('下载参考表清单 JSON');
    await act(() => download.click());
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ chapter_index: 0, caption: rows[1], header: ['原名', '编号'], rows: [
      ['纸张', cell], ['版样', '7'],
    ] });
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

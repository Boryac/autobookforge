// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { buildSelfCheckPowerShell } from './authoredPythonHandoff';
import { prepareSelfCheckManifest } from './authoredSelfCheckManifest';

const rows = ['Before', '哪一行是原稿答案？', '红色', '蓝色', '蓝色', '原稿明确写了蓝色。', 'After'];
const fixture: BookAst = { title: 'Authored question', source_kind: 'txt', total_blocks: rows.length, word_count: 0,
  chapters: [{ id: 'one', title: 'Current chapter', word_count: 0,
    blocks: rows.map(text => ({ kind: 'paragraph', text })) }],
};

it('rejects duplicate windows or options, nonmatching answers, and format/size boundary failures', () => {
  expect(prepareSelfCheckManifest(rows, 1, 2)?.answer).toBe(rows[4]);
  expect(prepareSelfCheckManifest(rows, 1, 2, 3)?.chapter_index).toBe(3);
  expect(prepareSelfCheckManifest(rows, 1, 2, -1)).toBeNull();
  const digest = 'ab'.repeat(32);
  expect(buildSelfCheckPowerShell("Author's book.txt", digest, 'reviewworksheet')).toContain("--authored-self-check './self-check.json' --style reviewworksheet");
  expect(buildSelfCheckPowerShell('../book.txt', digest, 'reviewworksheet')).toBeNull();
  expect(prepareSelfCheckManifest([...rows, ...rows], 1, 2)).toBeNull();
  expect(prepareSelfCheckManifest(['Q', 'A', 'A', 'A', 'Explain'], 0, 2)).toBeNull();
  expect(prepareSelfCheckManifest(['Q', 'A', 'B', 'C', 'Explain'], 0, 2)).toBeNull();
  expect(prepareSelfCheckManifest(['Q', 'A', 'B', 'A', ' x'], 0, 2)).toBeNull();
  expect(prepareSelfCheckManifest(['Q', 'A', 'B', 'A', '𠮷'.repeat(501)], 0, 2)).toBeNull();
  expect(prepareSelfCheckManifest(rows, 1, 1)).toBeNull();
  expect(prepareSelfCheckManifest(rows, 1, 7)).toBeNull();
});

it('downloads only exact verified self-check rows with the already authored answer and withholds the stale result', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:self-check-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('self-check.json');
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
  const choice = () => panel().querySelector('[aria-label="选择自查题原文"]')!;
  function select(index: number, value: string) {
    const control = choice().querySelectorAll('select')[index];
    control.value = value; control.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('制作作者旁注清单').click());
    await act(() => panel().querySelector<HTMLInputElement>('input[type="radio"][value="self-check"]')!.click());
    expect(panel().querySelector('[aria-label="选择自查题原文"]')).toBeNull();
    const raw = new TextEncoder().encode(rows.join('\r\n\r\n')).buffer;
    const file = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'input.txt', size: 256, arrayBuffer: async () => raw }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(() => select(0, '1'));
    await act(() => select(1, '2'));
    const preview = panel().querySelector('[aria-label="自查题清单预览"]')!;
    expect(preview.textContent).toContain(rows[1]);
    expect([...preview.querySelectorAll('li')].map(node => node.textContent)).toEqual(rows.slice(2, 4));
    expect(preview.textContent).toContain('答案' + rows[4]);
    expect(preview.textContent).toContain(rows[5]);
    expect(choice().textContent).toContain('答案和解析将包含在 EPUB 文件中');
    expect(anchor).not.toHaveBeenCalled();
    const download = button('下载自查题清单 JSON');
    await act(() => download.click());
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ chapter_index: 0, question: rows[1], options: rows.slice(2, 4), answer: rows[4], explanation: rows[5] });
    const command = () => panel().querySelector<HTMLTextAreaElement>('[name=self-check-command]');
    const consent = () => panel().querySelector<HTMLInputElement>('[name=self-check-consent]')!;
    expect(panel().querySelector<HTMLSelectElement>('[name=self-check-style]')!.value).toBe('literary');
    expect(command()).toBeNull();
    await act(() => consent().click());
    expect(command()!.value).toContain('--style literary');
    expect(command()!.value).toContain(createHash('sha256').update(new Uint8Array(raw)).digest('hex'));
    await act(() => select(2, 'practicefolio'));
    expect(command()).toBeNull();
    await act(() => consent().click());
    expect(command()!.value).toContain('--style practicefolio');
    await act(() => select(2, 'reviewworksheet'));
    expect(command()).toBeNull();
    await act(() => consent().click());
    expect(command()!.value).toContain("--authored-self-check './self-check.json' --style reviewworksheet");
    expect(JSON.parse(panel().querySelector<HTMLTextAreaElement>('[name=self-check-preview-json]')!.value).answer).toBe(rows[4]);
    await act(() => select(1, ''));
    expect(command()).toBeNull();
    expect(host.querySelector('#current')!.textContent).toBe(original);
    await act(() => host.querySelector<HTMLButtonElement>('#edit')!.click());
    expect(panel()).toBeNull();
    expect(anchor).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount()); host.remove(); anchor.mockRestore();
    if (create) Object.defineProperty(URL, 'createObjectURL', create); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revoke) Object.defineProperty(URL, 'revokeObjectURL', revoke); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    vi.unstubAllGlobals();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

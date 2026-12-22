// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { buildProcedurePowerShell } from './authoredPythonHandoff';
import { prepareProcedureManifest } from './authoredProcedureManifest';

const rows = ['Before', '校样流程', '先找原稿。', '核对标题。', '翻到测试页。', '核验页序。', '注意保留原稿。', 'After'];
const fixture: BookAst = { title: 'Authored procedure', source_kind: 'txt', total_blocks: rows.length, word_count: 0,
  chapters: [{ id: 'one', title: 'Current chapter', word_count: 0,
    blocks: rows.map(text => ({ kind: 'paragraph', text })) }],
};

it('rejects duplicate windows and invalid field counts and explicitly omits absent caution', () => {
  expect(prepareProcedureManifest(rows, 1, 1, 2, true)?.caution).toBe(rows[6]);
  expect(prepareProcedureManifest(rows, 1, 1, 2, false, 4)?.chapter_index).toBe(4);
  expect(prepareProcedureManifest(rows, 1, 1, 2, false, -1)).toBeNull();
  const sha = 'aa'.repeat(32);
  const cmd = buildProcedurePowerShell("Author's guide.txt", sha, 'labworksheet')!;
  expect(cmd).toContain("'./Author''s guide.txt'");
  expect(cmd).toContain("--authored-procedure './procedure.json' --style labworksheet");
  expect(cmd.indexOf(sha)).toBeLessThan(cmd.indexOf('New-Item'));
  expect(buildProcedurePowerShell('../guide.txt', sha, 'labworksheet')).toBeNull();
  expect(prepareProcedureManifest(rows, 1, 1, 2, false)).toEqual({ chapter_index: 0, title: rows[1],
    preparation: [rows[2]], steps: rows.slice(3, 5), verification: rows[5] });
  expect(prepareProcedureManifest(['T', 'A', 'B', 'V'], 0, 0, 2, false)?.preparation).toEqual([]);
  expect(prepareProcedureManifest(['T', 'A', 'B', 'V'], 0, 0, 2, true)).toBeNull();
  expect(prepareProcedureManifest([...rows, ...rows], 1, 1, 2, true)).toBeNull();
  expect(prepareProcedureManifest(rows, 1, 3, 2, false)).toBeNull();
  expect(prepareProcedureManifest(rows, 1, 1, 1, false)).toBeNull();
  expect(prepareProcedureManifest(['T', 'A', 'B', 'V', '𠮷'.repeat(321)], 0, 0, 2, true)).toBeNull();
});

it('downloads only exact verified procedure rows with explicit source caution and withholds the stale result', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, raw: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(raw)).digest()).buffer } });
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:procedure-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('procedure.json');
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
  const choice = () => panel().querySelector('[aria-label="选择技术流程原文"]')!;
  function select(index: number, value: string) {
    const control = choice().querySelectorAll('select')[index];
    control.value = value; control.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('制作作者旁注清单').click());
    await act(() => panel().querySelector<HTMLInputElement>('input[type="radio"][value="procedure"]')!.click());
    expect(panel().querySelector('[aria-label="选择技术流程原文"]')).toBeNull();
    const raw = new TextEncoder().encode(rows.join('\r\n\r\n')).buffer;
    const file = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'input.txt', size: 256, arrayBuffer: async () => raw }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(() => select(0, '1'));
    await act(() => select(1, '1'));
    await act(() => select(2, '2'));
    expect(panel().querySelector('[aria-label="技术流程清单预览"]')).toBeNull();
    await act(() => select(3, 'yes'));
    let preview = panel().querySelector('[aria-label="技术流程清单预览"]')!;
    expect(preview.textContent).toContain('Current chapter');
    expect([...preview.querySelectorAll('li')].map(node => node.textContent)).toEqual(rows.slice(2, 5));
    expect(preview.textContent).toContain(rows[5]);
    expect(preview.textContent).toContain(rows[6]);
    await act(() => select(3, 'no'));
    preview = panel().querySelector('[aria-label="技术流程清单预览"]')!;
    expect(preview.textContent).not.toContain(rows[6]);
    await act(() => select(3, 'yes'));
    expect(anchor).not.toHaveBeenCalled();
    const download = button('下载技术流程清单 JSON');
    await act(() => download.click());
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ chapter_index: 0, title: rows[1], preparation: [rows[2]],
      steps: rows.slice(3, 5), verification: rows[5], caution: rows[6] });
    const command = () => panel().querySelector<HTMLTextAreaElement>('[name=procedure-command]');
    await act(() => select(4, 'labworksheet'));
    expect(command()).toBeNull();
    await act(() => panel().querySelector<HTMLInputElement>('[name=procedure-consent]')!.click());
    expect(command()!.value).toContain('--style labworksheet');
    expect(command()!.value).toContain(createHash('sha256').update(new Uint8Array(raw)).digest('hex'));
    await act(() => select(4, 'stepmanual'));
    expect(command()).toBeNull();
    await act(() => panel().querySelector<HTMLInputElement>('[name=procedure-consent]')!.click());
    expect(command()!.value).toContain('--style stepmanual');
    await act(() => select(3, 'no'));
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

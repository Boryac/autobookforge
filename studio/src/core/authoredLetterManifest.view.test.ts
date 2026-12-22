// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { buildLetterPowerShell } from './authoredPythonHandoff';
import { prepareLetterManifest } from './authoredLetterManifest';

const rows = ['Before', '暮春十一日', '敬爱的老师：', '我们沿着纸桥向南走。', '石阶上仍有微光。', '小林敬上', 'After'];
const expected = { chapter_index: 0, date: rows[1], salutation: rows[2], paragraphs: rows.slice(3, 5), signoff: rows[5] };
const fixture: BookAst = { title: 'Letter', source_kind: 'txt', total_blocks: rows.length, word_count: 0,
  chapters: [{ id: 'one', title: 'Single chapter', word_count: 0,
    blocks: rows.map(text => ({ kind: 'paragraph', text })) }],
};

it('checks exact adjacent unique rows and boundary/field constraints', () => {
  expect(prepareLetterManifest(rows, 1, 2)).toEqual(expected);
  expect(prepareLetterManifest(rows, 1, 2, 3)).toEqual({ ...expected, chapter_index: 3 });
  expect(prepareLetterManifest(rows, 1, 2, -1)).toBeNull();
  const digest = 'ab'.repeat(32);
  const command = buildLetterPowerShell("Author's letter.txt", digest, 'letterdesk')!;
  expect(command).toContain("--authored-letter './letter.json' --style letterdesk");
  expect(command.indexOf(digest)).toBeLessThan(command.indexOf('New-Item'));
  expect(buildLetterPowerShell('../letter.txt', digest, 'letterdesk')).toBeNull();
  expect(prepareLetterManifest([...rows, ...rows], 1, 2)).toBeNull();
  expect(prepareLetterManifest(rows, 1, 0)).toBeNull();
  expect(prepareLetterManifest(rows, 1, 5)).toBeNull();
  expect(prepareLetterManifest(rows, 4, 2)).toBeNull();
  expect(prepareLetterManifest(['x'.repeat(101), 'To:', 'Body', 'Signoff'], 0, 1)).toBeNull();
  expect(prepareLetterManifest(['𠮷'.repeat(100), 'To:', '𠮷'.repeat(850), 'Signoff'], 0, 1)?.chapter_index).toBe(0);
  expect(prepareLetterManifest(['Date', 'To:', 'Body\u2028split', 'Signoff'], 0, 1)).toBeNull();
});

it('reuses the exact verified TXT for two modes and downloads only the explicit letter without changing source', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:letter-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('letter.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(fixture, 'desktop-local') }),
      h('button', { id: 'edit', onClick: () => store.updateBlockText('one', 3, 'Changed text') }),
      h('output', { id: 'current' }, JSON.stringify(store.ast)), h(StudioMode));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  const panel = () => host.querySelector('[aria-label="作者旁注清单"]')!;
  const choice = () => panel().querySelector('[aria-label="选择书信原文"]')!;
  function choose(select: HTMLSelectElement, value: string) {
    select.value = value; select.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    await act(() => button('制作作者旁注清单')!.click());
    const original = host.querySelector('#current')!.textContent;
    const bytes = new TextEncoder().encode(rows.join('\r\n\r\n')).buffer;
    const picker = panel().querySelector<HTMLInputElement>('input[type=file]')!;
    const read = vi.fn(async () => bytes);
    Object.defineProperty(picker, 'files', { configurable: true, value: [{ name: 'source.txt', size: 256, arrayBuffer: read }] });
    await act(async () => { picker.dispatchEvent(new Event('change', { bubbles: true })); });
    const mode = (value: string) => panel().querySelector<HTMLInputElement>(`input[type="radio"][value="${value}"]`)!;
    await act(() => mode('letter').click());
    expect(button('下载书信清单 JSON')).toBeUndefined();
    await act(() => choose(choice().querySelectorAll('select')[0], '1'));
    await act(() => choose(choice().querySelectorAll('select')[1], '2'));
    const preview = panel().querySelector('[aria-label="书信清单预览"]')!;
    expect(preview.textContent).toContain(expected.date);
    expect([...preview.querySelectorAll('li')].map(node => node.textContent)).toEqual(expected.paragraphs);
    expect(preview.textContent).toContain(expected.signoff);
    expect(anchor).not.toHaveBeenCalled();
    await act(() => button('下载书信清单 JSON')!.click());
    expect(anchor).toHaveBeenCalledTimes(1);
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result)); reader.onerror = reject;
      reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual(expected);
    const commandField = () => panel().querySelector<HTMLTextAreaElement>('[name=letter-command]');
    await act(() => choose(panel().querySelector<HTMLSelectElement>('[name=letter-style]')!, 'letterdesk'));
    expect(commandField()).toBeNull();
    await act(() => panel().querySelector<HTMLInputElement>('[name=letter-consent]')!.click());
    expect(commandField()!.value).toContain(createHash('sha256').update(new Uint8Array(bytes)).digest('hex'));
    expect(JSON.parse(panel().querySelector<HTMLTextAreaElement>('[name=letter-manifest]')!.value)).toEqual(expected);
    await act(() => choose(panel().querySelector<HTMLSelectElement>('[name=letter-style]')!, 'correspondencedocket'));
    expect(commandField()).toBeNull();
    await act(() => panel().querySelector<HTMLInputElement>('[name=letter-consent]')!.click());
    expect(commandField()!.value).toContain("--authored-letter './letter.json' --style correspondencedocket");
    await act(() => choose(choice().querySelectorAll('select')[1], '1'));
    expect(commandField()).toBeNull();
    expect(host.querySelector('#current')!.textContent).toBe(original);
    await act(() => mode('sidenote').click());
    expect(panel().querySelector('[aria-label="书信清单预览"]')).toBeNull();
    await act(() => mode('letter').click());
    expect(button('下载书信清单 JSON')).toBeUndefined();
    expect(read).toHaveBeenCalledTimes(1);
    await act(() => choose(choice().querySelectorAll('select')[0], '1'));
    await act(() => choose(choice().querySelectorAll('select')[1], '2'));
    await act(() => host.querySelector<HTMLButtonElement>('#edit')!.click());
    expect(panel()).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); anchor.mockRestore();
    if (create) Object.defineProperty(URL, 'createObjectURL', create); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revoke) Object.defineProperty(URL, 'revokeObjectURL', revoke); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    vi.unstubAllGlobals();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

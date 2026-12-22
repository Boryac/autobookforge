// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioPublicEditionHistory } from '../components/StudioPublicEditionHistory';
import { encodePublicEditionHistory } from './studioPublicEditionHistory';

const entries = [
  { version: '1.0', date: '2024-02-29', changes: ['初版。'] },
  { version: '1.1', date: '2024-02-29', changes: ['修订已公开注释。'] },
];
it('requires publication opt-in, exact chronological Gregorian dates, unique versions and native UTF-8 limits', () => {
  expect(encodePublicEditionHistory(entries, false)).toBeNull();
  expect(JSON.parse(encodePublicEditionHistory(entries, true)!)).toEqual({
    schema: 'autobookforge.public-edition-history.v1', public: true, entries,
  });
  for (const date of ['2023-02-29', '0000-01-01', '2024-02-30', '2024-02-28', '2024-02-29\n']) {
    expect(encodePublicEditionHistory([entries[0], { ...entries[1], date }], true)).toBeNull();
  }
  expect(encodePublicEditionHistory([entries[0], { ...entries[1], version: '1.0' }], true)).toBeNull();
  expect(encodePublicEditionHistory([entries[0], { ...entries[1], version: '版'.repeat(33) }], true)).toBeNull();
  expect(encodePublicEditionHistory([entries[0], { ...entries[1], changes: ['隐藏\u200f字'] }], true)).toBeNull();
  expect(encodePublicEditionHistory(Array.from({ length: 8 }, (_, i) =>
    ({ ...entries[0], version: String(i), changes: Array(5).fill('"'.repeat(360)) })), true)).toBeNull();
});
it('previews author-entered public history, saves exact JSON only after opt-in, and hides old command on edit', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const before = Object.getOwnPropertyDescriptor(URL, 'createObjectURL'), rev = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  let blob: Blob | undefined;
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (value: Blob) => { blob = value; return 'blob:history'; } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const download = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('history.json');
  });
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
  async function write(node: HTMLInputElement | HTMLTextAreaElement, value: string) {
    const proto = node instanceof HTMLInputElement ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
    const set = Object.getOwnPropertyDescriptor(proto, 'value')!.set!;
    await act(async () => { set.call(node, value); node.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  try {
    await act(async () => root.render(h(StudioPublicEditionHistory)));
    await act(async () => button('准备公开版本历史').click());
    for (const [index, item] of entries.entries()) {
      const form = host.querySelectorAll('fieldset')[index];
      await write(form.querySelectorAll('input')[0], item.version);
      await write(form.querySelectorAll('input')[1], item.date);
      await write(form.querySelector('textarea')!, item.changes[0]);
    }
    expect(host.querySelector('ol')?.textContent).toContain(entries[1].changes[0]);
    expect(button('保存公开 history.json').disabled).toBe(true);
    expect(download).not.toHaveBeenCalled();
    await act(async () => host.querySelector<HTMLInputElement>('input[type=checkbox]')!.click());
    await act(async () => button('保存公开 history.json').click());
    const text = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result)); reader.onerror = reject; reader.readAsText(blob!);
    });
    expect(JSON.parse(text).entries).toEqual(entries);
    expect(host.querySelector('textarea[readonly]')?.textContent).toContain('--public-edition-history');
    await write(host.querySelector('fieldset textarea')!, '更新公开文字。');
    expect(host.querySelector<HTMLInputElement>('input[type=checkbox]')!.checked).toBe(false);
    expect(host.querySelector('textarea[readonly]')).toBeNull();
  } finally {
    await act(async () => root.unmount()); host.remove(); download.mockRestore();
    if (before) Object.defineProperty(URL, 'createObjectURL', before); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (rev) Object.defineProperty(URL, 'revokeObjectURL', rev); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    vi.unstubAllGlobals();
  }
});

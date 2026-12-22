// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioAuthoredCodeExample } from '../components/StudioAuthoredCodeExample';
import { buildCodeExamplePowerShell } from './authoredPythonHandoff';
import { closedCodeExampleFences, codeExampleJson, prepareCodeExample } from './authoredCodeExampleManifest';
// @ts-ignore Vitest uses Node crypto; the renderer uses Web Crypto.
import { createHash } from 'node:crypto';

const authored = ['题签', '   ~~~text', '\t<x>  ', '', '  \ufeff字\t', '   ~~~~ \t', '\t ', '原文说明。'];
const manifest = { chapter_index: 1, caption: authored[0], code_rows: authored.slice(2,5), note: authored[7] };
it('preserves exact literal payload and excludes transport delimiters and blank separators', () => {
  const match = prepareCodeExample(authored, closedCodeExampleFences(authored), 1, 1);
  expect(match?.manifest).toEqual(manifest);
  expect(match?.span).toEqual({ first: 0, start: 1, end: 5, last: 7 });
});
it('holds duplicate, incomplete, oversized, all-empty, or nested-adjacent matches', () => {
  const cases = [
    [...authored, 'next chapter', ...authored],
    authored.slice(0,5),
    [...authored.slice(0,2), 'a'.repeat(513), ...authored.slice(5)],
    [...authored.slice(0,2), '\t ', '', ...authored.slice(5)],
    ['~~~', 'other', '~~~', ...authored.slice(1)],
  ];
  for (const [index, text] of cases.entries()) {
    expect(prepareCodeExample(text, closedCodeExampleFences(text), index === 4 ? 3 : 1, 0)).toBeNull();
  }
  const pin = 'ab'.repeat(32);
  expect(buildCodeExamplePowerShell('../source.txt', pin, pin, 'codefolio')).toBeNull();
  expect(buildCodeExamplePowerShell('source.txt', pin, 'invalid', 'codefolio')).toBeNull();
});
it('requires source, physical location, chapter, and re-consent when selecting the codefolio style', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer | Uint8Array) =>
    Uint8Array.from(createHash('sha256').update(ArrayBuffer.isView(bytes) ? bytes : new Uint8Array(bytes)).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name=' + name + ']')!;
  const command = () => get<HTMLTextAreaElement>('code-example-command');
  async function enter(name: string, value: string) {
    const node = get<HTMLInputElement>(name), set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    await act(() => { set.call(node, value); node.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  try {
    await act(() => root.render(h(StudioAuthoredCodeExample)));
    await act(() => host.querySelector('button')!.click());
    const original = '\ufeff' + authored.join('\r\n');
    const raw = new TextEncoder().encode(original).buffer;
    const file = get<HTMLInputElement>('code-example-source');
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'source.txt', size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => file.dispatchEvent(new Event('change', { bubbles: true })));
    await enter('code-example-opener', '2');
    expect(host.querySelector('pre')).toBeNull();
    await enter('code-example-chapter', '1');
    expect(host.querySelector('code')?.textContent).toBe(manifest.code_rows.join('\n') + '\n');
    expect(host.querySelector('code x')).toBeNull();
    expect(command()).toBeNull();
    await act(async () => get<HTMLInputElement>('code-example-consent').click());
    expect(command().value).toContain("--authored-code-example './code-example.json' --style literary");
    expect(command().value).toContain(createHash('sha256').update(original).digest('hex'));
    expect(command().value).toContain(createHash('sha256').update(codeExampleJson(manifest)).digest('hex'));
    const style = get<HTMLSelectElement>('code-example-style');
    await act(() => { style.value = 'codefolio'; style.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(command()).toBeNull();
    await act(async () => get<HTMLInputElement>('code-example-consent').click());
    expect(command().value).toContain('--style codefolio');
    await enter('code-example-chapter', '0');
    expect(command()).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals();
  }
});

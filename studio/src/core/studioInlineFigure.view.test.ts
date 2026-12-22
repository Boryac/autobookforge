// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioInlineFigure } from '../components/StudioInlineFigure';
import { buildInlineFigurePowerShell } from './authoredPythonHandoff';
import { prepareStudioInlineFigure } from './studioInlineFigure';

const rows = ['First paragraph.', 'Second paragraph.'];
const sourceSha = 'ab'.repeat(32);
const png = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC'), char => char.charCodeAt(0));
const pngSha = createHash('sha256').update(png).digest('hex') as string;
const image = { name: 'plate.png', sha256: pngSha, pixels: 1 };

it('emits the native exact-anchor manifest and checks both loaded assets before the preview directory', () => {
  expect(prepareStudioInlineFigure(rows, 3, 1, image, 'Dark pixel', 'Test plate')).toEqual({
    chapter_index: 3, after_paragraph: rows[1], png: image.name, sha256: pngSha, alt: 'Dark pixel', caption: 'Test plate',
  });
  expect(prepareStudioInlineFigure([...rows, rows[1]], 3, 1, image, 'Dark pixel', 'Test plate')).toBeNull();
  expect(prepareStudioInlineFigure(rows, 3, 1, { ...image, name: '../plate.png' }, 'Dark pixel', 'Test plate')).toBeNull();
  expect(prepareStudioInlineFigure(rows, 3, 1, image, 'dark\npixel', 'Test plate')).toBeNull();

  const command = buildInlineFigurePowerShell("Author's book.txt", sourceSha, image.name, pngSha)!;
  expect(command).toContain("'./Author''s book.txt'");
  expect(command).toContain("Get-FileHash -LiteralPath './plate.png'");
  expect(command).toContain("--inline-figure './inline-figure.json'");
  for (const digest of [sourceSha, pngSha]) expect(command.indexOf(digest)).toBeLessThan(command.indexOf('New-Item'));
  expect(buildInlineFigurePowerShell('book.txt', sourceSha, '..\\public.png', pngSha)).toBeNull();
  expect(buildInlineFigurePowerShell('book.txt', sourceSha, image.name, pngSha + '\n')).toBeNull();
});

it('hashes real local PNG bytes, holds back command until consent and revokes on replacement', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, raw: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(raw)).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]');
  async function write(name: string, text: string) {
    const node = get<HTMLInputElement | HTMLSelectElement>(name)!;
    const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node), 'value')!.set!;
    await act(async () => {
      set.call(node, text);
      node.dispatchEvent(new Event(node instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
    });
  }
  async function choose(name: string, bytes: ArrayBuffer) {
    const node = get<HTMLInputElement>('inline-figure-image')!;
    Object.defineProperty(node, 'files', { configurable: true, value: [{ name, size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => { node.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  try {
    await act(async () => root.render(createElement(StudioInlineFigure, {
      rows, chapterIndex: 3, sourceName: 'book.txt', sourceSha, current: () => true, busy: false,
    })));
    await choose(image.name, png.buffer);
    await write('inline-figure-anchor', '1');
    await write('inline-figure-alt', 'Dark pixel');
    await write('inline-figure-caption', 'Test plate');
    expect(get('inline-figure-command')).toBeNull();
    await act(async () => get('inline-figure-consent')!.click());
    expect(JSON.parse(get<HTMLTextAreaElement>('inline-figure-json')!.value).sha256).toBe(pngSha);
    expect(get<HTMLTextAreaElement>('inline-figure-command')?.value).toContain(pngSha);
    await choose('bad.png', new Uint8Array([0]).buffer);
    expect(get('inline-figure-command')).toBeNull();
    expect(host.querySelector('[role=status]')?.textContent).toContain('无法核对 PNG');
    await choose(image.name, png.buffer);
    expect(get('inline-figure-command')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});

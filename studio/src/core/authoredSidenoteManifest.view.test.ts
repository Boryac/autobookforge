// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { prepareSidenoteManifest, verifySidenoteTxt } from './authoredSidenoteManifest';

const lines = ['River marker', 'Authored note; do not infer', 'Following passage'];
const fixture: BookAst = { title: 'Draft', source_kind: 'txt', total_blocks: 3, word_count: 0,
  chapters: [{ id: 'one', title: 'Original chapter', word_count: 0,
    blocks: lines.map(text => ({ kind: 'paragraph', text })) }],
};

it('requires exact UTF-8 input lines and a unique, adjacent, bounded pair', () => {
  const chapter = fixture.chapters[0];
  expect(verifySidenoteTxt(fixture, chapter, lines.join('\r\n\r\n'))).toEqual(lines);
  expect(verifySidenoteTxt(fixture, chapter, lines.join('\n') + '\nExtra')).toBeNull();
  expect(verifySidenoteTxt(fixture, chapter, ' ' + lines.join('\n'))).toBeNull();
  expect(verifySidenoteTxt({ ...fixture, source_kind: 'markdown' }, chapter, lines.join('\n'))).toBeNull();
  expect(verifySidenoteTxt({ ...fixture, chapters: [chapter, chapter] }, chapter, lines.join('\n'))).toBeNull();
  expect(prepareSidenoteManifest([...lines, ...lines], 0)).toBeNull();
  expect(prepareSidenoteManifest(['x', 'x'], 0)).toBeNull();
  expect(prepareSidenoteManifest(['𠮷'.repeat(800), '旁注'.repeat(210)], 0)?.chapter_index).toBe(0);
  expect(prepareSidenoteManifest(['𠮷'.repeat(801), 'note'], 0)).toBeNull();
  expect(prepareSidenoteManifest(['para', 'note\u2028hidden'], 0)).toBeNull();
});

it('requires a selected and verified TXT and only downloads confirmed exact original lines', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:sidenote-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(fixture, 'desktop-local') }),
      h('button', { id: 'portable', onClick: () => store.loadAst(fixture, 'portable') }),
      h('button', { id: 'edit', onClick: () => store.updateBlockText('one', 1, 'New note') }),
      h('output', { id: 'current' }, JSON.stringify(store.ast)), h(StudioMode));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  const panel = () => host.querySelector('[aria-label="作者旁注清单"]');
  function choose(file: () => Promise<ArrayBuffer>) {
    const picker = panel()!.querySelector<HTMLInputElement>('input[type=file]')!;
    Object.defineProperty(picker, 'files', { configurable: true, value: [{
      name: 'original.txt', size: 128, arrayBuffer: file,
    }] });
    picker.dispatchEvent(new Event('change', { bubbles: true }));
  }
  const bytes = (source: string) => new TextEncoder().encode(source).buffer;
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#portable')!.click());
    expect(panel()).toBeNull();
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('制作作者旁注清单')!.click());
    expect(button('下载旁注清单 JSON')).toBeUndefined();
    await act(async () => choose(async () => bytes('wrong')));
    expect(panel()?.textContent).toContain('未生成清单');
    await act(async () => choose(async () => bytes(lines.join('\n\n'))));
    await act(() => {
      const select = panel()!.querySelector('select')!;
      select.value = '0'; select.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(panel()?.querySelector('[aria-label="旁注清单预览"]')?.textContent).toContain(lines[1]);
    expect(anchor).not.toHaveBeenCalled();
    await act(() => button('下载旁注清单 JSON')!.click());
    expect(anchor).toHaveBeenCalledTimes(1);
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result)); reader.onerror = reject;
      reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ chapter_index: 0, paragraph: lines[0], note: lines[1] });
    expect(host.querySelector('#current')!.textContent).toBe(original);
    let finish!: (contents: ArrayBuffer) => void;
    await act(() => choose(() => new Promise(resolve => { finish = resolve; })));
    await act(() => host.querySelector<HTMLButtonElement>('#edit')!.click());
    await act(async () => finish(bytes(lines.join('\n'))));
    expect(panel()).toBeNull();
    expect(anchor).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount()); host.remove(); anchor.mockRestore();
    if (create) Object.defineProperty(URL, 'createObjectURL', create); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revoke) Object.defineProperty(URL, 'revokeObjectURL', revoke); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

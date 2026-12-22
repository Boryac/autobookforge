// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioAuthoredSidenote } from '../components/StudioAuthoredSidenote';
import type { BookAst } from '../types';
import { prepareAnnalManifest } from './authoredAnnalManifest';

vi.mock('../state/store', () => ({ useStudio: () => ({ busy: false, dirty: false,
  importOrigin: 'desktop-local', captureStudioBuild: () => () => true }) }));
const rows = ['崇宁甲申，未注明具体日期', '河岸第一次见潮。', '编者按：原记录保留。'];
const first = ['第一章 序言', '原书序言。'], second = ['第二章 纪事', '先行文字', ...rows, '续文。'];
const ast: BookAst = { title: '纪事试稿', source_kind: 'txt', total_blocks: first.length + second.length, word_count: 0,
  chapters: [first, second].map((items, i) => ({ id: String(i), title: items[0], word_count: 0,
    blocks: [{ kind: 'heading', text: items[0] }, ...items.slice(1).map(text => ({ kind: 'paragraph' as const, text }))] })),
};
it('finds one exact tuple, preserves author date labels, refuses duplicates, snippets and excess JSON bytes', () => {
  expect(prepareAnnalManifest(['Before', ...rows, 'After'], 1, 1)).toEqual({
    chapter_index: 1, date: rows[0], record: rows[1], editorial_note: rows[2],
  });
  expect(prepareAnnalManifest([...rows, ...rows], 0)).toBeNull();
  expect(prepareAnnalManifest(rows.slice(1), 0)).toBeNull();
  expect(prepareAnnalManifest(rows, 0, -1)).toBeNull();
  expect(prepareAnnalManifest([rows[0], '字'.repeat(6000), rows[2]], 0)).toBeNull();
});

it('verifies complete headed TXT, downloads exact chapter 1 selection and exposes only real CLI handoff', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  let blob: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL'), revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (value: Blob) => { blob = value; return 'blob:annal'; } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('annal-record.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const button = (name: string) => [...host.querySelectorAll('button')].find(node => node.textContent === name)!;
  async function load(lines: string[]) {
    const raw = new TextEncoder().encode(lines.join('\r\n\r\n')).buffer;
    const input = host.querySelector('input')!;
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name: 'book.txt', size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => { input.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  try {
    await act(async () => root.render(h(StudioAuthoredSidenote, { source: ast, chapter: ast.chapters[1] })));
    await act(async () => button('制作纪事条目清单').click());
    await load(second);
    expect(host.querySelector('select')).toBeNull();
    await load([...first, ...second]);
    await act(async () => {
      const select = host.querySelector('select')!; select.value = '1'; select.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(host.querySelector('[aria-label="纪事清单预览"]')?.textContent).toContain(rows[0]);
    await act(async () => button('下载纪事清单 JSON').click());
    const text = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result)); reader.onerror = reject; reader.readAsText(blob!);
    });
    expect(JSON.parse(text)).toEqual({ chapter_index: 1, date: rows[0], record: rows[1], editorial_note: rows[2] });
    expect(host.querySelector('textarea')?.value).toContain("--annal-record './annal-record.json'");
    await act(async () => root.render(h(StudioAuthoredSidenote, { source: ast, chapter: ast.chapters[0] })));
    expect(host.querySelector('[aria-label="纪事清单预览"]')).toBeNull();
    expect(host.querySelector('textarea')).toBeNull();
  } finally {
    await act(async () => root.unmount()); host.remove(); click.mockRestore();
    if (create) Object.defineProperty(URL, 'createObjectURL', create); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revoke) Object.defineProperty(URL, 'revokeObjectURL', revoke); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    vi.unstubAllGlobals();
  }
});

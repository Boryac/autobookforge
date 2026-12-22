// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioAuthoredResearchFolio } from '../components/StudioAuthoredResearchFolio';
import { encodeResearchFolio, researchArticle } from './authoredResearchFolioManifest';
import { buildResearchFolioPowerShell } from './authoredPythonHandoff';
import type { BookAst } from '../types';
// @ts-ignore Vitest supplies Node crypto; production uses Web Crypto.
import { createHash } from 'node:crypto';
vi.mock('../state/store', () => ({ useStudio: () => ({ busy: false, dirty: false, importOrigin: 'desktop-local', captureStudioBuild: () => () => true }) }));
const titles = ['第一章 河谷水文', '第二章 地方档案'];
const body = [['河谷水位比较', '张三', '比较两个观测期。', '河谷；水位', '论文正文一。'],
  ['地方档案时间标注', '李四', '整理原始档案。', '论文正文二。']];
const physical = body.flatMap((rows,i) => [titles[i], '', ...rows.flatMap(row => [row, ''])]);
const choices = [{ chapterIndex: 1, includeKeywords: false },{ chapterIndex: 0, includeKeywords: true }];
const ast: BookAst = { title: '样本', source_kind: 'txt', word_count: 0, total_blocks: 11, chapters: titles.map((title,i) =>
  ({ id: String(i), title, word_count: 0, blocks: [{ kind: 'heading', text: title }, ...body[i].map(text => ({ kind: 'paragraph' as const, text }))] })) };
it('encodes exact authorship in source order, keywords only by explicit election, and requires body after frontmatter', () => {
  const prepared = encodeResearchFolio(titles, body, physical, choices)!;
  expect(JSON.parse(prepared.json).articles).toEqual([
    { chapter_index: 0, heading: body[0][0], byline: body[0][1], abstract: body[0][2], keywords: body[0][3] },
    { chapter_index: 1, heading: body[1][0], byline: body[1][1], abstract: body[1][2] },
  ]);
  expect(researchArticle(body[1], titles[1], 1, true)).toBeNull();
  expect(researchArticle(body[1], body[1][0], 1, false)).toBeNull();
  expect(encodeResearchFolio(titles, body, physical, [choices[0],choices[0]])).toBeNull();
});
it('rejects duplicate raw sequences, fenced blocks, cross-selection overlap and unsafe names', () => {
  expect(encodeResearchFolio(titles, body, [...physical, ...body[1]], choices)).toBeNull();
  expect(encodeResearchFolio(titles, body, ['~~~', ...physical, '~~~'], choices)).toBeNull();
  const overlapping = [body[0], [...body[0].slice(1,4), '另一正文。']];
  expect(encodeResearchFolio(titles, overlapping, physical, choices)).toBeNull();
  const pinned = 'ab'.repeat(32);
  expect(buildResearchFolioPowerShell('../papers.txt', pinned, pinned, 'researchfolio')).toBeNull();
  expect(buildResearchFolioPowerShell('papers.txt', pinned, 'invalid', 'literary')).toBeNull();
});
it('requires raw exact source and author consent; style or selection changes withdraw the old command', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer | Uint8Array) =>
    Uint8Array.from(createHash('sha256').update(ArrayBuffer.isView(bytes) ? bytes : new Uint8Array(bytes)).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name=' + name + ']')!;
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
  async function select(name: string, value: string) {
    const node = get<HTMLSelectElement>(name);
    await act(() => { node.value = value; node.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  async function pick(text: string) {
    const raw = new TextEncoder().encode(text).buffer, input = get<HTMLInputElement>('research-folio-source');
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name: 'articles.txt', size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => input.dispatchEvent(new Event('change', { bubbles: true })));
  }
  try {
    await act(() => root.render(h(StudioAuthoredResearchFolio,{ ast })));
    await act(() => button('准备论文页清单').click());
    await pick(physical.join('\r\n').replace(body[1][1], '错误署名'));
    expect(get('research-folio-chapter')).toBeNull();
    const exact = '\ufeff' + physical.join('\r\n');
    await pick(exact);
    await select('research-folio-chapter','1');
    await act(() => button('确认加入此篇').click());
    await select('research-folio-chapter','0');
    await act(() => get<HTMLInputElement>('research-folio-keywords').click());
    await act(() => button('确认加入此篇').click());
    expect(get('research-folio-command')).toBeNull();
    await act(async () => get<HTMLInputElement>('research-folio-consent').click());
    const command = get<HTMLTextAreaElement>('research-folio-command').value;
    expect(command).toContain("--authored-research-folio './papers.json' --style literary");
    expect(command).toContain(createHash('sha256').update(exact).digest('hex'));
    expect(command).toContain(createHash('sha256').update(encodeResearchFolio(titles,body,physical,choices)!.json).digest('hex'));
    await select('research-folio-style','researchfolio');
    expect(get('research-folio-command')).toBeNull();
    await act(async () => get<HTMLInputElement>('research-folio-consent').click());
    expect(get<HTMLTextAreaElement>('research-folio-command').value).toContain('--style researchfolio');
    await act(() => button('移除此篇').click());
    expect(get('research-folio-command')).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals();
  }
});

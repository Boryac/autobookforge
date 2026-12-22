// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import {
  buildCompositionManifest, childMatchesChapter, compositionDraftRows, parseCompositionChild,
  compositionPairAllowed, locateCompositionRawSpan, verifyCompositionOriginal,
  type CompositionKind,
} from './authoredCompositionManifest';

const sourceChapter = (id: string, title: string, rows: string[]): BookAst['chapters'][number] => ({
  id, title, word_count: 0, blocks: [{ kind: 'heading', level: 2, text: title },
    ...rows.map(text => ({ kind: 'paragraph' as const, text }))],
});
const fixture: BookAst = { title: 'Composition', source_kind: 'txt', total_blocks: 10, word_count: 0,
  chapters: [
    sourceChapter('one', '第一章 山路', ['山路狭窄。', '原稿旁注。', '先到这里。']),
    sourceChapter('two', '第二章 访谈', ['地点？', '在桥头。', '原因？', '为了核对。', '随后离开。']),
  ],
};
const note = { chapter_index: 0, paragraph: '山路狭窄。', note: '原稿旁注。' };
const interview = { chapter_index: 1, exchanges: [
  { question: '地点？', answer: ['在桥头。'] }, { question: '原因？', answer: ['为了核对。'] },
] };
const longCell = 'ExactUnbrokenCatalogIdentifier'.repeat(6).slice(0, 160);
const table = { chapter_index: 0, caption: '材料表', header: ['原名', '本地编号'], rows: [['纸张', longCell]] };
const procedure = { chapter_index: 1, title: '校样工作', preparation: ['先准备底稿。'],
  steps: ['核对卷名。', '按顺序校对。'], verification: '确认页序。', caution: '保留原稿。' };
const technicalFixture: BookAst = { ...fixture, chapters: [
  sourceChapter('one', '第一章 山路', [table.caption, '原名 | 本地编号', '纸张 | ' + longCell, '其他资料。']),
  sourceChapter('two', '第二章 访谈', [procedure.title, ...procedure.preparation, ...procedure.steps,
    procedure.verification, procedure.caution, '随后结束。']),
] };
const panel = { chapter_index: 1, chapter_title: '第二章 访谈', title: '【系统】观察记录', rows: ['状态：照明已恢复。', '信标：东门 & 北窗。'] };
const systemFixture: BookAst = { ...fixture, chapters: [fixture.chapters[0], sourceChapter(
  'two', '第二章 访谈', ['此前是普通对话。', panel.title, ...panel.rows, '他们合上记录册。'],
)] };
const systemOriginal = systemFixture.chapters.flatMap(chapter => chapter.blocks.map(block => block.text)).join('\r\n\r\n');
const encode = (value: unknown) => new TextEncoder().encode(JSON.stringify(value)).buffer;
const parse = (kind: CompositionKind, value: unknown, filename = 'local.json') => parseCompositionChild(kind, filename, encode(value));

it('accepts only exact supported child schemas, filename bounds and duplicate-key-free UTF-8', () => {
  const examples: [CompositionKind, unknown][] = [
    ['chat', { chapter_index: 2, turns: [{ speaker: '甲', message: 'A', side: 'left' }, { speaker: '乙', message: 'B', side: 'right' }] }],
    ['epigraph', { chapter_index: 2, quote: 'Quote', attribution: 'Author' }],
    ['interview', interview],
    ['letter', { chapter_index: 2, date: 'Date', salutation: 'Hello', paragraphs: ['Body'], signoff: 'Bye' }],
    ['self-check', { chapter_index: 2, question: 'Q?', options: ['A', 'B'], answer: 'B', explanation: 'Because.' }],
    ['sidenote', note],
    ['timeline', { chapter_index: 2, title: 'T', events: [{ date_label: 'X', event: 'P' }, { date_label: 'Y', event: 'Q' }] }],
    ['verse', { chapter_index: 2, stanzas: [['A'], ['B']] }],
    ['reference-table', table], ['procedure', procedure], ['system-panel', panel],
  ];
  for (const [kind, value] of examples) expect(parse(kind, value)).not.toBeNull();
  for (const name of ['../note.json', 'folder/note.json', 'CON.json', 'Lpt2.json', 'Design.json', 'note.JSON', 'note.json\n'])
    expect(parse('sidenote', note, name)).toBeNull();
  const duplicate = new TextEncoder().encode('{"chapter_index":0,"paragraph":"x","note":"y","\\u006eote":"z"}').buffer;
  expect(parseCompositionChild('sidenote', 'local.json', duplicate)).toBeNull();
  const repeated = new TextEncoder().encode('{"chapter_index":1,"exchanges":[{"question":"q","question":"z","answer":["a"]},{"question":"x","answer":["y"]}]}').buffer;
  expect(parseCompositionChild('interview', 'local.json', repeated)).toBeNull();
  expect(parseCompositionChild('sidenote', 'local.json', new Uint8Array([0xc3, 0x28]).buffer)).toBeNull();
  expect(parse('sidenote', { ...note, chapter_index: -1 })).toBeNull();
  const float = new TextEncoder().encode('{"chapter_index":0.0,"paragraph":"p","note":"n"}').buffer;
  expect(parseCompositionChild('sidenote', 'local.json', float)).toBeNull();
  expect(parse('sidenote', { ...note, extra: 'name' })).toBeNull();
  expect(parse('interview', note)).toBeNull();
  expect(parse('epigraph', { chapter_index: 0, quote: 'Q', attribution: 'A'.repeat(161) })).toBeNull();
});

it('checks exact chapter index, unique original sequence, supported AST and two distinct kinds', () => {
  const rows = compositionDraftRows(fixture)!;
  const s1 = parse('sidenote', note, 'note.json')!, s2 = parse('interview', interview, 'interview.json')!;
  expect(childMatchesChapter(rows, s1, 0)).toBe(true);
  expect(childMatchesChapter(rows, s1, 1)).toBe(false);
  expect(childMatchesChapter([rows[0], [...rows[1], ...rows[0]]], s1, 0)).toBe(false);
  const wronglyPlaced = parse('epigraph', { chapter_index: 0, quote: '原稿旁注。', attribution: '先到这里。' })!;
  expect(childMatchesChapter(rows, wronglyPlaced, 0)).toBe(false);
  expect(compositionDraftRows({ ...fixture, source_kind: 'markdown' })).toBeNull();
  expect(compositionDraftRows({ ...fixture, chapters: [fixture.chapters[0], fixture.chapters[0]] })).toBeNull();
  const withNewline = { ...fixture, chapters: [...fixture.chapters] };
  withNewline.chapters[0] = sourceChapter('one', '第一章 山路', ['A\nB', 'C']);
  expect(compositionDraftRows(withNewline)).toBeNull();
  expect(buildCompositionManifest(fixture, rows, [
    { ...s1, chapter: fixture.chapters[0] }, { ...s2, chapter: fixture.chapters[1], name: 'NOTE.json' },
  ])).toBeNull();
  expect(buildCompositionManifest(fixture, rows, [
    { ...s1, chapter: fixture.chapters[0] }, { ...s2, chapter: fixture.chapters[1], kind: 'sidenote' },
  ])).toBeNull();
});

it('preserves long reference cells and exact technical source rows; rejects invalid or duplicate children', () => {
  const rows = compositionDraftRows(technicalFixture)!;
  const reference = parse('reference-table', table)!;
  const steps = parse('procedure', procedure)!;
  expect(reference.rows).toEqual(['材料表', '原名 | 本地编号', '纸张 | ' + longCell]);
  expect(steps.rows).toEqual(['校样工作', '先准备底稿。', '核对卷名。', '按顺序校对。', '确认页序。', '保留原稿。']);
  expect(childMatchesChapter(rows, reference, 0)).toBe(true);
  expect(childMatchesChapter(rows, steps, 1)).toBe(true);
  expect(childMatchesChapter([['材料表','原名|本地编号','纸张 | ' + longCell], rows[1]], reference, 0)).toBe(false);
  expect(childMatchesChapter([rows[0], [...rows[1], ...steps.rows]], steps, 1)).toBe(false);
  expect(parse('reference-table', { ...table, rows: [['纸张', longCell + 'A']] })).toBeNull();
  expect(parse('reference-table', { ...table, caption: '含|分隔符' })).toBeNull();
  expect(parse('reference-table', { ...table, header: ['A'.repeat(65), 'B'] })).toBeNull();
  expect(parse('reference-table', { ...table, rows: [['纸张', '1 | 2']] })).toBeNull();
  expect(parse('procedure', { ...procedure, caution: null })).toBeNull();
  expect(parse('procedure', { ...procedure, steps: ['仅一步。'] })).toBeNull();
  expect(parse('procedure', { ...procedure, preparation: ['一', '二', '三'] })).toBeNull();
  expect(parse('procedure', { ...procedure, caution: undefined, preparation: [] })?.rows)
    .toEqual([procedure.title, ...procedure.steps, procedure.verification]);
  const duplicate = new TextEncoder().encode(JSON.stringify(procedure).replace('"caution":', '"caution":"previous","caution":')).buffer;
  expect(parseCompositionChild('procedure', 'manual.json', duplicate)).toBeNull();
});

it('requires the system-panel chapter title, original full-text evidence, and a different chapter for all other placements', () => {
  const rows = compositionDraftRows(systemFixture)!;
  const original = verifyCompositionOriginal(systemFixture, rows, new TextEncoder().encode(systemOriginal).buffer)!;
  const system = parse('system-panel', panel, 'system-panel.json')!;
  const chapter = systemFixture.chapters[1];
  const selected = { ...system, chapter };
  const other = { ...parse('sidenote', note, 'note.json')!, chapter: systemFixture.chapters[0] };
  expect(childMatchesChapter(rows, system, 1, chapter)).toBe(true);
  expect(childMatchesChapter(rows, { ...system, chapterTitle: '其他章' }, 1, chapter)).toBe(false);
  expect(parse('system-panel', { ...panel, chapter_title: 'x'.repeat(91) })).toBeNull();
  expect(parse('system-panel', { ...panel, rows: [] })).toBeNull();
  expect(parse('system-panel', { ...panel, rows: ['x'.repeat(321)] })).toBeNull();
  expect(buildCompositionManifest(systemFixture, rows, [other, selected])).toBeNull();
  expect(buildCompositionManifest(systemFixture, rows, [other, selected], 'v1', [...original, panel.title, ...panel.rows])).toBeNull();
  expect(buildCompositionManifest(systemFixture, rows, [other, selected], 'v1', original)?.placements[1]).toEqual({
    kind: 'system-panel', chapter_title: panel.chapter_title, selection: 'system-panel.json',
  });
  const sameChapter = { ...parse('sidenote', { chapter_index: 1, paragraph: '此前是普通对话。', note: panel.title }, 'same.json')!, chapter };
  expect(compositionPairAllowed('system-panel', 'sidenote')).toBe(false);
  expect(buildCompositionManifest(systemFixture, rows, [selected, sameChapter], 'v2', original)).toBeNull();
  const dupBody = [...rows[1], panel.title, ...panel.rows];
  expect(childMatchesChapter([rows[0], dupBody], selected, 1, chapter)).toBe(false);
});

const compositionCases = [
  { input: fixture, firstKind: 'sidenote', firstName: 'note.json', firstLabel: '旁注', firstFile: note,
    secondKind: 'interview', secondName: 'interview.json', secondLabel: '访谈', secondFile: interview, originalTxt: undefined },
  { input: technicalFixture, firstKind: 'reference-table', firstName: 'table.json', firstLabel: '双列参考表', firstFile: table,
    secondKind: 'procedure', secondName: 'procedure.json', secondLabel: '技术流程', secondFile: procedure, originalTxt: undefined },
  { input: systemFixture, firstKind: 'sidenote', firstName: 'note.json', firstLabel: '旁注', firstFile: note,
    secondKind: 'system-panel', secondName: 'system-panel.json', secondLabel: '系统面板', secondFile: panel, originalTxt: systemOriginal },
];

it.each(compositionCases)('downloads verified $firstKind and $secondKind parent in chapter order', async ({ input, firstKind, firstName, firstLabel, firstFile, secondKind, secondName, secondLabel, secondFile, originalTxt }) => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:parent-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('design.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(input, 'desktop-local') }),
      h('button', { id: 'edit', onClick: () => store.updateBlockText('one', 1, 'New text') }),
      h('output', { id: 'current' }, JSON.stringify(store.ast)), h(StudioMode));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  const panel = () => host.querySelector('[aria-label="组合版式父清单"]');
  async function choose(index: string, type: string, filename: string, payload: unknown) {
    const chapter = panel()!.querySelector<HTMLSelectElement>('[aria-label="组合目标章节"]')!;
    const kind = panel()!.querySelector<HTMLSelectElement>('[aria-label="组合子清单种类"]')!;
    await act(() => { chapter.value = index; chapter.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(() => { kind.value = type; kind.dispatchEvent(new Event('change', { bubbles: true })); });
    const file = panel()!.querySelector<HTMLInputElement>('input[accept=".json,application/json"]')!;
    const bytes = encode(payload);
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: filename, size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('组装组合版式清单')!.click());
    if (originalTxt) {
      const chapterPick = panel()!.querySelector<HTMLSelectElement>('[aria-label="组合目标章节"]')!;
      const kindPick = panel()!.querySelector<HTMLSelectElement>('[aria-label="组合子清单种类"]')!;
      await act(() => { chapterPick.value = '1'; chapterPick.dispatchEvent(new Event('change', { bubbles: true })); });
      await act(() => { kindPick.value = 'system-panel'; kindPick.dispatchEvent(new Event('change', { bubbles: true })); });
      expect(panel()!.querySelector<HTMLInputElement>('input[accept=".json,application/json"]')?.disabled).toBe(true);
      const originalPicker = panel()!.querySelector<HTMLInputElement>('input[accept=".txt,text/plain"]')!;
      const bytes = new TextEncoder().encode(originalTxt).buffer;
      Object.defineProperty(originalPicker, 'files', { configurable: true,
        value: [{ name: 'complete.txt', size: bytes.byteLength, arrayBuffer: async () => bytes }] });
      await act(async () => { originalPicker.dispatchEvent(new Event('change', { bubbles: true })); });
    }
    await choose('1', secondKind, secondName, { ...secondFile, chapter_index: 0 });
    expect(panel()?.textContent).toContain('未添加');
    await choose('1', secondKind, secondName, secondFile);
    expect(button('预览组合父清单')?.disabled).toBe(true);
    await choose('0', firstKind, secondName[0].toUpperCase() + secondName.slice(1), firstFile);
    expect(panel()?.textContent).toContain('文件名与已选子清单重复');
    await choose('0', firstKind, firstName, firstFile);
    expect(button('下载组合父清单 design.json')).toBeUndefined();
    await act(() => button('预览组合父清单')!.click());
    const preview = panel()!.querySelector('[aria-label="组合父清单映射"]')!;
    expect([...preview.querySelectorAll('li')].map(node => node.textContent)).toEqual([
      '0 · 第一章 山路 · ' + firstLabel + ' · ' + firstName, '1 · 第二章 访谈 · ' + secondLabel + ' · ' + secondName,
    ]);
    expect(anchor).not.toHaveBeenCalled();
    expect(!!preview.querySelector('textarea')).toBe(!!originalTxt);
    await act(() => button('下载组合父清单 design.json')!.click());
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ schema: 'autobookforge.authored-composition.v1', placements: [
      { kind: firstKind, chapter_title: '第一章 山路', selection: firstName },
      { kind: secondKind, chapter_title: '第二章 访谈', selection: secondName },
    ] });
    expect(json).not.toContain('原稿旁注');
    expect(json).not.toContain(longCell);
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

const v2Body = ['开篇原话。', '原稿署名', '风依桥去', '水到岸回', '仍有正文。'];
const v2Fixture: BookAst = { ...fixture, chapters: [sourceChapter('single', '第一章 山路', v2Body)] };
const v2Original = [v2Fixture.chapters[0].title, ...v2Body].join('\r\n\r\n');
const epigraph = { chapter_index: 0, quote: v2Body[0], attribution: v2Body[1] };
const verse = { chapter_index: 0, stanzas: [v2Body.slice(2, 4)] };
const overlappingVerse = { chapter_index: 0, stanzas: [v2Body.slice(1, 3)] };

it('accepts only the four native pair kinds and proves unique disjoint spans in the full verified original', () => {
  for (const [a,b] of [
    ['epigraph', 'verse'], ['chat', 'sidenote'], ['procedure', 'reference-table'], ['interview', 'sidenote'],
  ] as [CompositionKind, CompositionKind][]) {
    expect(compositionPairAllowed(a, b)).toBe(true);
    expect(compositionPairAllowed(b, a)).toBe(true);
    expect(compositionPairAllowed(a, a)).toBe(false);
  }
  expect(compositionPairAllowed('verse', 'chat')).toBe(false);
  const rows = compositionDraftRows(v2Fixture)!, chapter = v2Fixture.chapters[0];
  const raw = verifyCompositionOriginal(v2Fixture, rows, new TextEncoder().encode(v2Original).buffer)!;
  expect(raw).toEqual([chapter.title, ...v2Body]);
  expect(verifyCompositionOriginal(v2Fixture, rows, new TextEncoder().encode(v2Original.replace('原稿署名','改写')).buffer)).toBeNull();
  const left = { ...parse('epigraph', epigraph, 'epigraph.json')!, chapter };
  const right = { ...parse('verse', verse, 'verse.json')!, chapter };
  const overlaps = { ...parse('verse', overlappingVerse, 'other.json')!, chapter };
  expect(locateCompositionRawSpan(raw, left)).toEqual({ start: 1, end: 3 });
  expect(locateCompositionRawSpan([...raw, ...raw], left)).toBeNull();
  expect(buildCompositionManifest(v2Fixture, rows, [left, right])).toBeNull();
  expect(buildCompositionManifest(v2Fixture, rows, [left, right], 'v2')).toBeNull();
  expect(buildCompositionManifest(v2Fixture, rows, [left, overlaps], 'v2', raw)).toBeNull();
  expect(buildCompositionManifest(v2Fixture, rows, [left, right, overlaps], 'v2', raw)).toBeNull();
  expect(buildCompositionManifest(v2Fixture, rows, [right, left], 'v2', raw)).toEqual({
    schema: 'autobookforge.authored-composition.v2', placements: [
      { kind: 'epigraph', chapter_title: chapter.title, selection: 'epigraph.json' },
      { kind: 'verse', chapter_title: chapter.title, selection: 'verse.json' },
    ],
  });
});

it('requires opt-in and the full raw TXT before downloading an approved nonoverlapping single-chapter v2 pair', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:v2-parent-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('design.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(v2Fixture, 'desktop-local') }),
      h('button', { id: 'edit', onClick: () => store.updateBlockText('single', 2, 'New text') }),
      h('output', { id: 'current' }, JSON.stringify(store.ast)), h(StudioMode));
  }
  const panel = () => host.querySelector('[aria-label="组合版式父清单"]');
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  const target = () => panel()!.querySelector<HTMLSelectElement>('[aria-label="组合目标章节"]')!;
  const kind = () => panel()!.querySelector<HTMLSelectElement>('[aria-label="组合子清单种类"]')!;
  function value(select: HTMLSelectElement, next: string) {
    select.value = next; select.dispatchEvent(new Event('change', { bubbles: true }));
  }
  async function upload(accept: string, name: string, contents: string) {
    const file = panel()!.querySelector<HTMLInputElement>('input[accept="' + accept + '"]')!;
    const bytes = new TextEncoder().encode(contents).buffer;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name, size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => { file.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  async function child(type: string, name: string, payload: unknown) {
    await act(() => value(target(), '0'));
    await act(() => value(kind(), type));
    await upload('.json,application/json', name, JSON.stringify(payload));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = host.querySelector('#current')!.textContent;
    await act(() => button('组装组合版式清单')!.click());
    const version = panel()!.querySelector('select')!;
    expect(version.value).toBe('v1');
    await act(() => value(version, 'v2'));
    expect(target().disabled).toBe(true);
    await upload('.txt,text/plain', 'draft.txt', v2Original + 'extra');
    expect(target().disabled).toBe(true);
    await upload('.txt,text/plain', 'draft.txt', v2Original);
    expect(target().disabled).toBe(false);
    await child('verse', 'overlap.json', overlappingVerse);
    await act(() => value(target(), '0'));
    expect(kind().querySelector<HTMLOptionElement>('option[value="chat"]')?.disabled).toBe(true);
    await child('epigraph', 'epigraph.json', epigraph);
    expect(panel()?.textContent).toContain('有重叠');
    await act(() => button('移除此子清单')!.click());
    await child('verse', 'verse.json', verse);
    await child('epigraph', 'epigraph.json', epigraph);
    expect(target().querySelector<HTMLOptionElement>('option[value="0"]')?.disabled).toBe(true);
    expect(button('下载组合父清单 design.json')).toBeUndefined();
    await act(() => button('预览组合父清单')!.click());
    const review = panel()!.querySelector('[aria-label="组合父清单映射"]')!;
    expect([...review.querySelectorAll('li')].map(node => node.textContent)).toEqual([
      '0 · 第一章 山路 · 章前引语 · epigraph.json · 原稿第 2–3 个非空行',
      '0 · 第一章 山路 · 诗节 · verse.json · 原稿第 4–5 个非空行',
    ]);
    const handoff = review.querySelector<HTMLTextAreaElement>('textarea')!;
    expect(handoff.value).toContain("'./draft.txt', './design.json', './epigraph.json', './verse.json'");
    expect(handoff.value).toContain('--authored-composition');
    expect(handoff.value).not.toContain(v2Body[0]);
    await act(() => button('下载组合父清单 design.json')!.click());
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    expect(JSON.parse(json)).toEqual({ schema: 'autobookforge.authored-composition.v2', placements: [
      { kind: 'epigraph', chapter_title: '第一章 山路', selection: 'epigraph.json' },
      { kind: 'verse', chapter_title: '第一章 山路', selection: 'verse.json' },
    ] });
    expect(json).not.toContain(v2Body[0]);
    expect(host.querySelector('#current')!.textContent).toBe(original);
    await act(() => value(version, 'v1'));
    expect(button('下载组合父清单 design.json')).toBeUndefined();
    expect(panel()!.querySelector('[aria-label="已核对的子清单"]')).toBeNull();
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

// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { parseStudioDraft, saveStudioDraft } from './portableStudioDraft';
import { compareStudioDraftSettings, compareStudioDraftVersions, exactStudioChapterWindow } from './compareStudioDraftVersions';
import { DEFAULT_OPTIONS, StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

const manuscript: BookAst = { title: '旧稿', source_kind: 'txt', total_blocks: 1, word_count: 2,
  chapters: [{ id: 'c1', title: '第一章', word_count: 2, blocks: [{ kind: 'paragraph', text: '正文' }] }] };

it('downloads an edited draft, reopens its contents only after confirmation, and ignores stale reads', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  let captured: Blob | undefined;
  const oldCreate = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const oldRevoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob;
    return 'blob:studio-test';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const clickAnchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness() {
    const studio = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => { studio.setMode('studio'); studio.loadAst(manuscript);
        studio.setOptions({ vertical: true, out_dir: 'private-machine-path', commercial: true, allow_noncommercial: true }); } }),
      h('button', { id: 'edit', onClick: () => studio.updateBlockText('c1', 0, '修改稿') }),
      h('button', { id: 'change', onClick: () => studio.setOptions({ vertical: false }) }),
      h('output', { id: 'result' }, JSON.stringify({ ast: studio.ast, options: studio.options, dirty: studio.dirty })),
      h(StudioMode));
  }
  const click = (selector: string) => host.querySelector<HTMLButtonElement>(selector)!.click();
  const button = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text);
  function choose(read: () => Promise<string | Uint8Array>) {
    const input = host.querySelector<HTMLInputElement>('input[type=file][accept=".json,application/json"]')!;
    Object.defineProperty(input, 'files', { configurable: true, value: [{ size: 500, arrayBuffer: async () => {
      const input = await read();
      return (typeof input === 'string' ? new TextEncoder().encode(input) : input).buffer;
    } }] });
    input.dispatchEvent(new Event('change', { bubbles: true }));
  }
  function state() { return JSON.parse(host.querySelector('#result')!.textContent!); }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    expect(host.querySelector('input[type=file][accept=".json,application/json"]')).not.toBeNull();
    await act(() => click('#seed'));
    await act(() => click('#edit'));
    await act(() => button('保存草稿副本')!.click());
    expect(clickAnchor).toHaveBeenCalledTimes(1);
    const json = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result)); reader.onerror = reject;
      reader.readAsText(captured!);
    });
    expect(json).not.toContain('private-machine-path');
    expect(json).not.toContain('allow_noncommercial');
    const portable = parseStudioDraft(json);
    expect(portable.ast.chapters[0].blocks[0].text).toBe('修改稿');
    expect(portable.options.vertical).toBe(true);
    let finish!: (preview: string) => void;
    await act(() => choose(() => new Promise(resolve => { finish = resolve; })));
    await act(() => click('#change'));
    await act(async () => finish(json));
    expect(button('确认打开草稿')).toBeUndefined();
    const handheld = JSON.stringify({ ...JSON.parse(json), ast: { ...portable.ast, title: '带走的草稿',
      chapters: [{ ...portable.ast.chapters[0], blocks: [{ kind: 'paragraph', text: '旧版正文' }] }] } });
    await act(async () => choose(async () => handheld));
    expect(state().ast.title).toBe('旧稿');
    expect(host.textContent).toContain('打开草稿会替换这些编辑');
    await act(() => button('只读对比当前稿件')!.click());
    const compare = host.querySelector('section[aria-label="草稿版本对比"]')!;
    expect(compare.querySelector('del')?.textContent).toBe('旧版正文');
    expect(compare.querySelector('ins')?.textContent).toBe('修改稿');
    expect(compare.querySelector('caption')?.textContent).toBe('项目书目信息对比');
    await act(() => button('选取旧版书名')!.click());
    expect(state().ast.title).toBe('旧稿');
    expect(button('确认复制所选书目字段')).toBeTruthy();
    await act(() => button('取消复制')!.click());
    expect(button('确认复制所选书目字段')).toBeFalsy();
    const direction = [...compare.querySelectorAll('tr')].find(row => row.querySelector('th')?.textContent === '排版方向');
    expect([...direction!.querySelectorAll('td')].map(cell => cell.textContent)).toEqual(['竖排', '横排']);
    expect(state().ast.title).toBe('旧稿');
    await act(() => button('选取旧版书名')!.click());
    await act(() => click('#change'));
    expect(button('确认复制所选书目字段')).toBeFalsy();
    expect(host.querySelector('section[aria-label="草稿版本对比"]')).toBeNull();
    await act(async () => choose(async () => handheld));
    await act(() => button('只读对比当前稿件')!.click());
    const beforeMetadataCopy = state();
    await act(() => button('选取旧版书名')!.click());
    await act(() => button('确认复制所选书目字段')!.click());
    const afterMetadataCopy = state();
    expect(afterMetadataCopy.ast.title).toBe('带走的草稿');
    expect(afterMetadataCopy.ast.chapters).toStrictEqual(beforeMetadataCopy.ast.chapters);
    expect(afterMetadataCopy.options).toStrictEqual(beforeMetadataCopy.options);
    expect(afterMetadataCopy.ast.author).toBe(beforeMetadataCopy.ast.author);
    expect(host.textContent).toContain('已复制所选书目字段');
    await act(async () => choose(async () => handheld));
    await act(() => button('确认打开草稿')!.click());
    expect(state().ast.title).toBe('带走的草稿');
    expect(state().options.vertical).toBe(true);
    expect(state().options.out_dir).toBe('private-machine-path');
    expect(state().options.commercial).toBe(false);
    expect(state().options.allow_noncommercial).toBe(false);
    await act(async () => choose(async () => new Uint8Array([0xc3, 0x28])));
    expect(host.textContent).toContain('无法读取 Studio 草稿');
    expect(state().ast.title).toBe('带走的草稿');
    expect(state().dirty).toBe(false);
  } finally {
    await act(() => root.unmount()); host.remove(); clickAnchor.mockRestore();
    if (oldCreate) Object.defineProperty(URL, 'createObjectURL', oldCreate); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (oldRevoke) Object.defineProperty(URL, 'revokeObjectURL', oldRevoke);
    env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

it('rejects unrecognized schema, options and duplicate chapter IDs', () => {
  const json = saveStudioDraft(manuscript, DEFAULT_OPTIONS);
  const data = JSON.parse(json);
  expect(() => parseStudioDraft(json.replace('"schema":', '"schema":"earlier","schema":'))).toThrow(/Duplicate/);
  expect(() => parseStudioDraft(json.replace('"vertical":', '"vertical":false,"\\u0076ertical":'))).toThrow(/Duplicate/);
  expect(() => parseStudioDraft(JSON.stringify({ ...data, schema: 'unknown' }))).toThrow();
  expect(() => parseStudioDraft(JSON.stringify({ ...data, options: { ...data.options, out_dir: 'C:/private' } }))).toThrow();
  expect(() => parseStudioDraft(JSON.stringify({ ...data, ast: { ...data.ast, chapters: [data.ast.chapters[0], data.ast.chapters[0]] } }))).toThrow();
});

it('matches stable chapter IDs, ignores shifts from insertion, and rejects ambiguous or oversized comparison', () => {
  const chapter = (id: string, body = id) => ({ id, title: id, word_count: 0,
    blocks: [{ kind: 'paragraph' as const, text: body }] });
  const old = { ...manuscript, chapters: [chapter('removed'), chapter('a'), chapter('b')] };
  const now = { ...manuscript, chapters: [chapter('new'), chapter('a', 'edited'), chapter('b')] };
  expect(compareStudioDraftVersions(now, old)?.rows).toEqual([
    { id: 'new', title: 'new', added: true },
    { id: 'a', title: 'a', blocksChanged: true, exact: { block: 1, before: 'a', after: 'edited' } },
    { id: 'removed', title: 'removed', removed: true },
  ]);
  const swapped = { ...now, chapters: [chapter('b'), chapter('a')] };
  expect(compareStudioDraftVersions(swapped, old)?.rows.filter(row => row.moved).map(row => row.id)).toEqual(['b', 'a']);
  expect(compareStudioDraftVersions({ ...now, chapters: [chapter('a'), chapter('a')] }, old)).toBeNull();
  expect(compareStudioDraftVersions({ ...now, chapters: [chapter('a', 'x'.repeat(500_001))] }, old)).toBeNull();
});

it('shows authored preference differences but ignores local paths and rights', () => {
  const previous = parseStudioDraft(saveStudioDraft(manuscript, DEFAULT_OPTIONS)).options;
  expect(compareStudioDraftSettings({ ...DEFAULT_OPTIONS, out_dir: 'local', commercial: true, allow_noncommercial: true }, previous)).toEqual([]);
  expect(compareStudioDraftSettings({ ...DEFAULT_OPTIONS, vertical: true, base_font_size: 22, enable_ruby: false }, previous)).toEqual([
    { key: 'vertical', label: '排版方向', previous: '横排', current: '竖排' },
    { key: 'base_font_size', label: '正文字号', previous: '预设默认', current: '22 px' },
    { key: 'enable_ruby', label: '旁注标音', previous: '开启', current: '关闭' },
  ]);
});

it('compares two explicit snapshots and one exact chapter without loading either into the workbench', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const first: BookAst = { ...manuscript, title: 'A private snapshot', total_blocks: 3, word_count: 4,
    chapters: [{ id: 'stable', title: 'Old heading', word_count: 4, blocks: [
      { kind: 'paragraph', text: 'P' }, { kind: 'quote', text: 'AA' }, { kind: 'paragraph', text: 'Z' },
    ] }] };
  const second: BookAst = { ...first, title: 'B private snapshot', total_blocks: 4, word_count: 5,
    chapters: [{ id: 'stable', title: 'New heading', word_count: 5, blocks: [
      { kind: 'paragraph', text: 'P' }, { kind: 'heading', level: 2, text: 'BB' },
      { kind: 'paragraph', text: 'C' }, { kind: 'paragraph', text: 'Z' },
    ] }] };
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const latest: { ast: BookAst | null } = { ast: null };
  function Harness() {
    latest.ast = useStudio().ast;
    return h(StudioMode);
  }
  function selectFile(input: HTMLInputElement, snapshot: BookAst) {
    const bytes = new TextEncoder().encode(saveStudioDraft(snapshot, DEFAULT_OPTIONS));
    Object.defineProperty(input, 'files', { configurable: true, value: [{ size: bytes.length, arrayBuffer: async () => bytes.buffer }] });
    input.dispatchEvent(new Event('change', { bubbles: true }));
  }
  const button = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text)!;
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => selectFile(host.querySelector<HTMLInputElement>('[aria-label="打开草稿文件"]')!, first));
    await act(() => button('与另一份草稿只读对比').click());
    await act(async () => selectFile(host.querySelector<HTMLInputElement>('[aria-label="选择快照 B"]')!, second));
    expect(latest.ast).toBeNull();
    const metadataDiff = host.querySelector('table');
    expect(metadataDiff?.textContent).toContain('书名A private snapshotB private snapshot');
    expect(metadataDiff?.textContent).toContain('语言');
    await act(() => {
      const picker = host.querySelector<HTMLSelectElement>('[aria-label="两份草稿只读对比"] select')!;
      picker.value = 'stable';
      picker.dispatchEvent(new Event('change', { bubbles: true }));
    });
    const comparison = host.querySelector('[aria-label="精确章节变化窗口"]')!;
    expect(comparison.textContent).toContain('前方共同 1 块，末尾共同 1 块');
    expect(comparison.querySelector('[aria-label="快照 A 变化范围"]')?.textContent).toContain('引文AA');
    expect(comparison.querySelector('[aria-label="快照 B 变化范围"]')?.textContent).toContain('标题 H2BB');
    expect(comparison.querySelector('[aria-label="快照 B 变化范围"]')?.textContent).toContain('段落C');
    expect(comparison.textContent).toContain('Old heading');
    expect(comparison.textContent).toContain('New heading');
    expect(latest.ast).toBeNull();
    await act(async () => selectFile(host.querySelector<HTMLInputElement>('[aria-label="选择快照 B"]')!,
      { ...second, chapters: [{ ...second.chapters[0], id: 'other' }] }));
    expect(host.querySelector('[aria-label="精确章节变化窗口"]')).toBeNull();
    expect(host.textContent).toContain('没有相同章节标识');
    expect(latest.ast).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

it('returns only exact changed counts for oversized windows and declines ambiguous chapter IDs', () => {
  const old = { ...manuscript, chapters: [{ ...manuscript.chapters[0], blocks: [{ kind: 'paragraph' as const, text: 'x'.repeat(241) }] }] };
  const changed = exactStudioChapterWindow(old, manuscript, 'c1')!;
  expect(changed).toMatchObject({ beforeCount: 1, afterCount: 1, unchangedPrefix: 0, unchangedSuffix: 0 });
  expect(changed.before).toBeUndefined();
  expect(exactStudioChapterWindow({ ...old, chapters: [...old.chapters, ...old.chapters] }, manuscript, 'c1')).toBeNull();
});

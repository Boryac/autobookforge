// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { parseStudioDraft, saveStudioDraft } from './portableStudioDraft';
import { compareStudioDraftVersions } from './compareStudioDraftVersions';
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
    expect(state().ast.title).toBe('旧稿');
    await act(() => click('#change'));
    expect(host.querySelector('section[aria-label="草稿版本对比"]')).toBeNull();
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

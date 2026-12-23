// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core';
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest provides Node crypto for the exact source digest.
import { createHash } from 'node:crypto';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const nav = '上一章 | 目录 | 下一章\r\n';
const source = '\uFEFF' + nav + '正文\r\n';
const bytes = new TextEncoder().encode(source);
const scope = { start: 0, end: bytes.length };
const effective = '\uFEFF正文\r\n';
const buildBook = (title: string): BookAst => ({
  title, source_kind: 'txt', word_count: 2, total_blocks: 1,
  chapters: [{ id: 'chapter-1', title: '第一章', word_count: 2, blocks: [{ kind: 'paragraph', text: '正文' }] }],
});

it.each([false, true])('stages exact native cleaning without replacing the dirty manuscript (rollback: %s)', async rollback => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', {
    getRandomValues: (values: Uint8Array) => { values.fill(9); return values; },
    subtle: { digest: async (_: string, data: ArrayBuffer) =>
      Uint8Array.from(createHash('sha256').update(new Uint8Array(data)).digest()).buffer },
  });
  const before = Object.getOwnPropertyDescriptor(window, '__TAURI_INTERNALS__');
  Object.defineProperty(window, '__TAURI_INTERNALS__', { configurable: true, value: {} });
  const call = vi.mocked(invoke);
  call.mockImplementation(async command => {
    if (command === 'studio_workbench_preview') return {
      scope, preview_id: 7, revision: 1024, truncated: false,
      patches: [{ id: 3, span: { start: 3, end: 3 + new TextEncoder().encode(nav).length }, original: nav,
        replacement: null, kind: 'Strip', level: 'L1', reason: 'nav-exact', confidence: 1, status: 'Proposed' }],
    };
    if (command === 'studio_workbench_approve_selected') return {
      state: 'applied', revision: 1025, effective_text: effective, rollback_available: true,
    };
    if (command === 'studio_workbench_preview_structure') return buildBook('已复核章节样稿');
    if (command === 'studio_workbench_rollback_last') return {
      state: 'rolled_back', revision: 1026, effective_text: source, rollback_available: false,
    };
    throw new Error('Unexpected native command: ' + command);
  });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return createElement('div', null,
      createElement('button', { id: 'seed', onClick: () => {
        store.setMode('studio'); store.loadAst(buildBook('在编原稿'));
      } }),
      createElement('button', { id: 'dirty', onClick: () => store.updateBlockText('chapter-1', 0, '尚未保存的正文') }),
      store.mode === 'studio' ? createElement(StudioMode) : null,
      createElement('output', { id: 'current' }, store.ast?.title),
      createElement('output', { id: 'body' }, store.ast?.chapters[0]?.blocks[0]?.text));
  }
  const button = (title: string, parent: ParentNode = host) =>
    [...parent.querySelectorAll('button')].find(item => item.textContent === title)!;
  const stage = () => host.querySelector('[aria-label="原生清洗稿章节预览"]');
  const current = () => host.querySelector('#current')?.textContent;
  const currentBody = () => host.querySelector('#body')?.textContent;
  async function named(name: string) {
    const control = host.querySelector<HTMLInputElement | HTMLButtonElement>('[name="' + name + '"]');
    expect(control).not.toBeNull();
    await act(async () => control!.click());
  }
  try {
    await act(async () => root.render(createElement(StudioProvider, { children: createElement(Harness) })));
    await act(async () => host.querySelector<HTMLButtonElement>('#seed')!.click());
    await act(async () => host.querySelector<HTMLButtonElement>('#dirty')!.click());
    expect(currentBody()).toBe('尚未保存的正文');
    await act(async () => button('更换稿件').click());
    await act(async () => button('导入前清洗 TXT').click());
    const input = host.querySelector<HTMLInputElement>('[name="cleaning-source"]')!;
    Object.defineProperty(input, 'files', { configurable: true, value: [
      { name: 'author-original.txt', size: bytes.length, arrayBuffer: async () => bytes.buffer },
    ] });
    await act(async () => input.dispatchEvent(new Event('change', { bubbles: true })));
    await named('native-navigation-preview');
    await named('native-navigation-patch-3');
    await named('native-navigation-apply');
    expect(stage()).toBeNull();
    expect(current()).toBe('在编原稿');
    expect(call.mock.calls.some(([command]) => command === 'studio_workbench_preview_structure')).toBe(false);

    await named('native-navigation-preview-structure');
    const [preview] = call.mock.calls.find(([command]) => command === 'studio_workbench_preview')!.slice(1);
    const draftId = (preview as { request: { draft_id: string } }).request.draft_id;
    expect(call).toHaveBeenCalledWith('studio_workbench_preview_structure', {
      request: { draft_id: draftId, source, scope, current_revision: 1025 },
    });
    expect(stage()?.textContent).toContain('已复核章节样稿');
    expect(stage()?.textContent).toContain('未保存');
    expect(current()).toBe('在编原稿');
    expect(currentBody()).toBe('尚未保存的正文');
    if (rollback) {
      const oldConfirm = button('应用已预览书稿', stage()!);
      await named('native-navigation-rollback');
      expect(stage()).toBeNull();
      await act(async () => oldConfirm.click());
      expect(current()).toBe('在编原稿');
      expect(currentBody()).toBe('尚未保存的正文');
      expect(host.querySelector<HTMLTextAreaElement>('[name="native-navigation-result"]')?.value).toBe(source.replaceAll('\r\n', '\n'));
    } else {
      await act(async () => button('应用已预览书稿', stage()!).click());
      expect(current()).toBe('已复核章节样稿');
      expect(currentBody()).toBe('正文');
    }
    expect(call.mock.calls.map(([command]) => command)).toEqual([
      'studio_workbench_preview', 'studio_workbench_approve_selected', 'studio_workbench_preview_structure',
      ...(rollback ? ['studio_workbench_rollback_last'] : []),
    ]);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    if (before) Object.defineProperty(window, '__TAURI_INTERNALS__', before);
    else Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
    vi.resetAllMocks();
    vi.unstubAllGlobals();
  }
});

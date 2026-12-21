// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { App } from '../App';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
// @ts-expect-error Reader catalog is a native ESM module without TypeScript declarations.
import { parseReaderInput } from '../../../web/reader/catalog.mjs';

it('downloads only the explicitly selected current chapter once, after local confirmation', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const draft: BookAst & { source_path: string; private_notes: string[] } = {
    title: '试读书稿', author: '署名', source_kind: 'txt', total_blocks: 2, word_count: 2,
    source_path: 'PRIVATE_PATH', private_notes: ['PRIVATE_NOTE'],
    chapters: [
      { id: 'PRIVATE_FIRST_ID', title: 'UNSELECTED_TITLE', word_count: 1, blocks: [{ kind: 'paragraph', text: 'UNSELECTED_BODY' }] },
      { id: 'PRIVATE_SECOND_ID', title: '选中章节', word_count: 1, blocks: [{ kind: 'paragraph', text: '完整原文 <段落> 🦉' }] },
    ],
  };
  const original = JSON.stringify(draft);
  const create = vi.fn((_blob: Blob) => 'blob:reader-sample-test');
  const revoke = vi.fn();
  const url = URL;
  class LocalURL extends url {
    static createObjectURL = create;
    static revokeObjectURL = revoke;
  }
  vi.stubGlobal('URL', LocalURL);
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function(this: HTMLAnchorElement) {
    expect(this.download).toBe('studio-reader-sample.json');
    expect(this.getAttribute('href')).toBe('blob:reader-sample-test');
  });
  const store: { ast: BookAst | null } = { ast: null };
  function Harness() {
    const { ast, loadAst, setMode } = useStudio();
    store.ast = ast;
    return h('div', null,
      h('button', { id: 'load', onClick: () => { loadAst(structuredClone(draft)); setMode('studio'); } }),
      h('button', { id: 'mode', onClick: () => setMode('quick') }),
      h(App));
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => Array.from(host.querySelectorAll('button')).find(b => b.textContent === label)!;
  const outline = (index: number) => host.querySelectorAll<HTMLButtonElement>('.abf-tree-title')[index];
  const load = () => host.querySelector<HTMLButtonElement>('#load')!.click();
  const prepare = () => button('准备单章试读');
  const confirm = () => button('下载试读 JSON');
  const box = () => host.querySelector('[aria-label="单章试读确认"]');
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => { load(); });
    expect(prepare()?.disabled).toBe(true);
    await act(async () => { outline(1).click(); });
    await act(async () => { prepare().click(); });
    expect(box()?.textContent).toContain('选中章节');
    expect(box()?.textContent).toContain('完整正文');
    expect(box()?.textContent).toContain('不提供访问控制');
    expect(create).not.toHaveBeenCalled();
    const trigger = prepare();
    const outside = host.querySelector<HTMLButtonElement>('#load')!;
    outside.focus();
    await act(async () => { outside.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); });
    expect(box()).not.toBeNull();
    expect(document.activeElement).toBe(outside);
    const staleConfirm = confirm();
    staleConfirm.focus();
    const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    await act(async () => { staleConfirm.dispatchEvent(escape); staleConfirm.click(); });
    expect(box()).toBeNull();
    expect(escape.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(trigger);
    expect(create).not.toHaveBeenCalled();

    await act(async () => { trigger.click(); });
    const cancel = box()!.querySelector<HTMLButtonElement>('button')!;
    expect(document.activeElement).toBe(cancel);
    await act(async () => { cancel.click(); confirm().click(); });
    expect(box()).toBeNull();
    expect(document.activeElement).toBe(trigger);
    expect(create).not.toHaveBeenCalled();

    await act(async () => { trigger.click(); });
    const obsoleteCancel = box()!.querySelector<HTMLButtonElement>('button')!;
    await act(async () => { obsoleteCancel.click(); outline(0).focus(); outline(0).click(); });
    expect(box()).toBeNull();
    expect(document.activeElement).toBe(outline(0));
    expect(create).not.toHaveBeenCalled();
    await act(async () => { outline(1).click(); });

    await act(async () => { outline(0).click(); prepare().click(); });
    expect(box()).toBeNull();
    await act(async () => { outline(1).click(); });
    await act(async () => { prepare().click(); });
    await act(async () => { outline(0).click(); confirm().click(); });
    expect(create).not.toHaveBeenCalled();
    await act(async () => { outline(1).click(); });
    await act(async () => { prepare().click(); });
    await act(async () => { load(); confirm().click(); });
    expect(create).not.toHaveBeenCalled();
    expect(prepare().disabled).toBe(true);

    await act(async () => { outline(1).click(); });
    await act(async () => { prepare().click(); });
    await act(async () => { host.querySelector<HTMLButtonElement>('#mode')!.click(); confirm().click(); });
    expect(create).not.toHaveBeenCalled();

    await act(async () => { load(); });
    await act(async () => { outline(1).click(); });
    await act(async () => { prepare().click(); });
    const storedDraft = store.ast;
    const storedBytes = JSON.stringify(storedDraft);
    await act(async () => { confirm().click(); confirm().click(); });
    expect(create).toHaveBeenCalledTimes(1);
    expect(anchor).toHaveBeenCalledTimes(1);
    const blob = create.mock.calls[0][0];
    expect(blob.type).toBe('application/json;charset=utf-8');
    const reader = new FileReader();
    const raw = await new Promise<string>((resolve, reject) => {
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject;
      reader.readAsText(blob);
    });
    const edition = parseReaderInput(JSON.parse(raw)).works[0].editions[0];
    expect(edition).toMatchObject({ sample: true, chapters: [
      { title: '选中章节', paragraphs: ['完整原文 <段落> 🦉'] },
    ] });
    expect(edition.chapters).toHaveLength(1);
    expect(raw).not.toMatch(/PRIVATE_|UNSELECTED_|source_path|private_notes/);
    expect(JSON.stringify(draft)).toBe(original);
    expect(store.ast).toBe(storedDraft);
    expect(JSON.stringify(store.ast)).toBe(storedBytes);
    expect(host.querySelector('.abf-studio-export-receipt')).toBeNull();
  } finally {
    await act(() => root.unmount());
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ProofreadCanvas } from '../components/views/Proofread';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

vi.mock('../ipc', async importOriginal => {
  const actual = await importOriginal<typeof import('../ipc')>();
  return { ...actual, isTauri: () => true };
});
const chapterSource = '章名\n\n中文一。。\n\n第二段';
const sample: BookAst = {
  title: 'Source fixture', source_kind: 'txt', word_count: 10, total_blocks: 3,
  chapters: [{ id: 'one', title: 'Chapter A', word_count: 10, blocks: [
    { kind: 'heading', text: '章名' }, { kind: 'paragraph', text: '中文一。。' }, { kind: 'paragraph', text: '第二段' },
  ] }],
};
function Harness() {
  const { ast, loadAst, dirty } = useStudio();
  useEffect(() => { loadAst(sample); }, [loadAst]);
  return <><ProofreadCanvas /><output>{JSON.stringify({ paragraphs: ast?.chapters[0].blocks.map(b => b.text), dirty })}</output></>;
}

it('routes the current Proofread paragraph to the native APIs and changes only the explicit in-memory subset', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const old = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const preview = vi.spyOn(api, 'editorialPreview').mockImplementation(async request => ({
    preview_id: 101, revision: 1024, scope: request.scope, truncated: false,
    patches: [
      { id: 1, span: { start: 8, end: 14 }, original: '中文', replacement: '短文', kind: 'Review', level: 'L2', reason: 'fixture review', confidence: 1, status: 'Proposed' },
      { id: 2, span: { start: 20, end: 23 }, original: '。', replacement: null, kind: 'Strip', level: 'L2', reason: 'fixture punctuation', confidence: 1, status: 'Proposed' },
    ],
  }));
  const approve = vi.spyOn(api, 'editorialApproveSelected').mockResolvedValue({
    state: 'applied', rollback_available: true, revision: 1025, effective_text: '章名\n\n中文一。\n\n第二段',
  });
  const rollback = vi.spyOn(api, 'editorialRollbackLast').mockResolvedValue({
    state: 'rolled_back', rollback_available: false, revision: 1026, effective_text: chapterSource,
  });
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const first = () => element.querySelector('details')!;
  const button = (prefix: string) => [...first().querySelectorAll('button')].find(b => b.textContent?.trim().startsWith(prefix))!;
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const before = element.querySelector('output')!.textContent;
    expect(before).toBe(JSON.stringify({ paragraphs: ['章名','中文一。。','第二段'], dirty: false }));
    expect(approve).not.toHaveBeenCalled();
    await act(async () => { first().open = true; button('生成本地建议').click(); });
    expect(preview.mock.calls[0][0]).toMatchObject({ source: chapterSource, scope: { start: 8, end: 23 } });
    const choices = first().querySelectorAll<HTMLInputElement>('fieldset input[type=checkbox]');
    expect(choices).toHaveLength(2);
    expect(approve).not.toHaveBeenCalled();
    await act(() => choices[1].click());
    expect(approve).not.toHaveBeenCalled();
    await act(async () => { button('仅采纳所选到内存预览').click(); });
    expect(approve.mock.calls[0][0]).toEqual({ draft_id: preview.mock.calls[0][0].draft_id, preview_id: 101, current_revision: 1024, source: chapterSource, patch_ids: [2] });
    expect(first().textContent).toContain('中文一。\n\n第二段');
    expect(element.querySelector('output')!.textContent).toBe(before);
    const selection = first().querySelector('select')!;
    const chooseNext = () => act(() => { selection.value = '2'; selection.dispatchEvent(new Event('change', { bubbles: true })); });
    await chooseNext();
    expect(selection.value).toBe('1');
    expect(button('保留当前段落')).toBeDefined();
    expect(preview).toHaveBeenCalledTimes(1);
    expect(rollback).not.toHaveBeenCalled();
    await act(() => button('保留当前段落').click());
    expect(selection.value).toBe('1');
    await act(async () => { button('撤销上一次内存采纳').click(); });
    expect(rollback.mock.calls[0][0]).toMatchObject({ draft_id: preview.mock.calls[0][0].draft_id, current_revision: 1025, source: chapterSource });
    expect(element.querySelector('output')!.textContent).toBe(before);
    await act(async () => { button('生成本地建议').click(); });
    await act(() => first().querySelector<HTMLInputElement>('fieldset input[type=checkbox]')!.click());
    await act(async () => { button('仅采纳所选到内存预览').click(); });
    expect(approve).toHaveBeenCalledTimes(2);
    await chooseNext();
    await act(() => button('切换段落').click());
    expect(selection.value).toBe('2');
    expect(first().querySelector('fieldset')).toBeNull();
    expect(preview).toHaveBeenCalledTimes(2);
    expect(rollback).toHaveBeenCalledTimes(1);
    await act(async () => { button('生成本地建议').click(); });
    expect(preview.mock.calls[2][0].scope.start).toBe(25);
    expect(element.querySelector('output')!.textContent).toBe(before);
  } finally {
    await act(() => root.unmount());
    element.remove();
    env.IS_REACT_ACT_ENVIRONMENT = old;
    vi.restoreAllMocks();
  }
});


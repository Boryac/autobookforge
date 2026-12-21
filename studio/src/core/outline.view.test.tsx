// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import { LayoutContext } from '../components/views/LayoutStudio';
import type { BookAst } from '../types';

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const sample: BookAst = {
  title: 'Fixture', source_kind: 'txt', total_blocks: 0, word_count: 0,
  chapters: Array.from({ length: 14 }, (_, index) => ({
    id: `chapter-${index + 1}`, title: `Chapter ${index + 1}`, blocks: [], word_count: 0,
  })),
};

const grouped: BookAst = { ...sample,
  studio_volumes: [{ id: 'v1', name: 'Group A', chapter_ids: ['chapter-2', 'chapter-3'] }],
};

function Harness() {
  const { ast, loadAst, setLayout, setAst } = useStudio();
  useEffect(() => { loadAst(grouped); setLayout({ chapterIdx: 2 }); }, [loadAst, setLayout]);
  return <><LayoutContext /><button onClick={() => ast && setAst({ ...ast, title: 'Intervening draft edit' })}>Edit draft</button><output>{ast?.chapters.map(chapter => chapter.id).join(',')}</output><output id="outline-draft">{JSON.stringify(ast)}</output></>;
}

it('reveals all chapters, moves non-adjacent selections, anchors the active chapter, and undoes in the real browser IPC fallback', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (prefix: string) => {
    const found = [...element.querySelectorAll('button')].find(node => node.textContent?.startsWith(prefix));
    if (!found) throw Error(`Button not found: ${prefix}`);
    return found;
  };
  const reorder = vi.spyOn(api, 'structureEdit');
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    expect(element.querySelector('[aria-current="true"]')?.textContent).toBe('Chapter 3');
    await act(() => button('显示更多章节').click());
    await act(() => button('批量排序').click());
    const selected = (chapter: number) => element.querySelector<HTMLInputElement>(`input[aria-label="选择「Chapter ${chapter}」"]`)!;
    await act(() => selected(2).click());
    await act(() => selected(14).click());
    const originalIds = sample.chapters.map(chapter => chapter.id);
    const expected = ['chapter-2', 'chapter-14', ...originalIds.filter(id => id !== 'chapter-2' && id !== 'chapter-14')];
    const currentOrder = () => element.querySelector('output')?.textContent;
    await act(async () => { button('置顶').click(); });
    const preview = element.querySelector('#outline-reorder-preview')!;
    expect(preview?.textContent).toContain('Group A');
    expect(preview?.textContent).toContain('chapter-14');
    expect(currentOrder()).toBe(originalIds.join(','));
    expect(reorder).not.toHaveBeenCalled();
    await act(() => button('取消移动').click());
    expect(element.querySelector('#outline-reorder-preview')).toBeNull();
    await act(() => button('置顶').click());
    await act(() => button('Edit draft').click());
    expect(element.querySelector('#outline-reorder-preview')).toBeNull();
    expect(reorder).not.toHaveBeenCalled();
    await act(() => button('置顶').click());
    await act(async () => { button('确认移动').click(); });
    const deadline = Date.now() + 3000;
    while (currentOrder() !== expected.join(',') && Date.now() < deadline) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 20)); });
    }
    expect(currentOrder()).toBe(expected.join(','));
    expect(reorder).toHaveBeenCalledTimes(1);
    expect(reorder).toHaveBeenCalledWith(expect.objectContaining({ title: 'Intervening draft edit' }), { kind: 'reorder', chapter_ids: expected });
    expect(element.querySelector('[aria-current="true"]')?.textContent).toBe('Chapter 3');
    await act(() => button('撤销大纲修改').click());
    expect(currentOrder()).toBe(originalIds.join(','));
    expect(element.querySelector('[aria-current="true"]')?.textContent).toBe('Chapter 3');
  } finally {
    await act(() => root.unmount());
    reorder.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('previews exactly the selected stable IDs, discards stale/cancelled plans, and applies one undoable batch without moving chapters', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const model = (): BookAst => JSON.parse(element.querySelector('#outline-draft')!.textContent!);
  const button = (prefix: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim().startsWith(prefix));
  const selected = (n: number) => element.querySelector<HTMLInputElement>(`input[aria-label="选择「Chapter ${n}」"]`)!;
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const visibleBefore = model();
    await act(() => button('显示更多章节')!.click());
    await act(() => button('批量排序')!.click());
    await act(() => selected(14).click());
    await act(() => selected(2).click());
    const panel = [...element.querySelectorAll('details')].find(details => details.querySelector('summary')?.textContent === '批量重命名')!;
    await act(() => { panel.open = true; });
    await act(() => button('预览标题修改')!.click());
    const rows = () => [...panel.querySelectorAll<HTMLTableRowElement>('tbody tr')].map(row => [...row.cells].map(cell => cell.textContent));
    expect(rows()).toEqual([['Chapter 2', '1. Chapter 2'], ['Chapter 14', '2. Chapter 14']]);
    expect(model()).toEqual(visibleBefore);
    await act(() => button('取消预览')!.click());
    expect(button('确认批量重命名')).toBeUndefined();
    await act(() => button('预览标题修改')!.click());
    await act(() => selected(3).click());
    expect(button('确认批量重命名')).toBeUndefined();
    expect(panel.textContent).toContain('请重新预览');
    await act(() => selected(3).click());
    await act(() => button('预览标题修改')!.click());
    await act(async () => { button('确认批量重命名')!.click(); });
    const deadline = Date.now() + 3000;
    while (model().chapters[13].title !== '2. Chapter 14' && Date.now() < deadline) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 20)); });
    }
    const after = model();
    expect(after.chapters.map(c => c.id)).toEqual(visibleBefore.chapters.map(c => c.id));
    expect(after.chapters.map(c => c.title)).toEqual(visibleBefore.chapters.map((c, i) => i === 1 ? '1. Chapter 2' : i === 13 ? '2. Chapter 14' : c.title));
    expect(after.studio_volumes).toEqual(visibleBefore.studio_volumes);
    expect(after.chapters.map(c => c.blocks)).toEqual(visibleBefore.chapters.map(c => c.blocks));
    expect(element.querySelector('[aria-current="true"]')?.textContent).toBe('Chapter 3');
    await act(() => button('撤销大纲修改')!.click());
    expect(model()).toEqual(visibleBefore);
    expect(button('撤销大纲修改')).toBeUndefined();
  } finally {
    await act(() => root.unmount());
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

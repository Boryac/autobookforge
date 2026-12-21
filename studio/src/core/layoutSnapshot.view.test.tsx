// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioProvider, useStudio } from '../state/store';
import { LayoutCanvas } from '../components/views/LayoutStudio';
import type { BookAst } from '../types';

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const sample = (text: string): BookAst => ({
  title: 'Same book title', source_kind: 'txt', total_blocks: 1, word_count: text.length,
  chapters: [{ id: 'one', title: 'Chapter 1', blocks: [{ kind: 'paragraph', text }], word_count: text.length }],
});
function Harness() {
  const { ast, loadAst, setAst, setOptions } = useStudio();
  useEffect(() => { loadAst(sample('first paragraph')); }, [loadAst]);
  return <><LayoutCanvas />
    <button onClick={() => { if (ast) setAst({ ...ast, chapters: sample('revised paragraph').chapters }); setOptions({ preset: 'business' }); }}>Change draft</button>
    <button onClick={() => loadAst(sample('a new manuscript with the same title'))}>Import another source</button>
  </>;
}

it('wires the actual layout preview to a captured baseline and never reuses it for another import with the same title', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (text: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim() === text)!;
  async function waitFor(check: () => boolean) {
    for (let i = 0; i < 70; i++) {
      if (check()) return;
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(check()).toBe(true);
  }
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => button('快照对比').click());
    await act(() => button('将当前稿设为基准').click());
    await act(() => button('Change draft').click());
    await act(() => button('生成对比快照').click());
    await waitFor(() => element.querySelectorAll('iframe[sandbox]').length === 2);
    expect(element.querySelector('iframe[title="已记录的基准"]')?.getAttribute('srcdoc')).toContain('first paragraph');
    expect(element.querySelector('iframe[title="当前草稿"]')?.getAttribute('srcdoc')).toContain('revised paragraph');
    await act(() => button('Import another source').click());
    expect(element.querySelectorAll('iframe').length).toBe(0);
    expect(button('改用导入稿')).toBeUndefined();
    await act(() => button('生成对比快照').click());
    await waitFor(() => element.querySelectorAll('iframe[sandbox]').length === 2);
    expect(element.querySelector('iframe[title="导入稿 · 当前排版"]')?.getAttribute('srcdoc')).toContain('a new manuscript with the same title');
  } finally {
    await act(() => root.unmount());
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

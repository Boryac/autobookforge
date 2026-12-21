// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { App } from '../App';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it.each(['current', 'original', 'blank', 'new'] as const)('handles %s chapter identity without a false match', async issue => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const chapter = (id: string, text: string): BookAst['chapters'][number] => ({
    id, title: text, blocks: [{ kind: 'paragraph', text }], word_count: 0,
  });
  const id = issue === 'blank' ? '  ' : 'reused';
  const baseline: BookAst = {
    title: 'Identity fixture', chapters: [chapter(id, '原稿段落'), chapter('valid', '可校对原稿')],
    total_blocks: 2, word_count: 0, source_kind: 'txt',
  };
  const current = { ...baseline, chapters: [chapter(id, '改写段落'), chapter('valid', '可校对修订')] };
  if (issue === 'original') baseline.chapters.push(chapter(id, '错误基线'));
  if (issue === 'current') current.chapters.push(chapter(id, '错误草稿'));
  if (issue === 'new') baseline.chapters.shift();
  function Harness() {
    const { loadAst, setAst, setMode } = useStudio();
    return h('div', null,
      h('button', { id: 'load-diff', onClick: () => { loadAst(baseline); setAst(current); setMode('studio'); } }),
      h(App));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#load-diff')!.click());
    const inspector = host.querySelector('.abf-col.inspector')!;
    if (issue === 'new') {
      expect(inspector.querySelector('.abf-diff-body .ins')?.textContent).toBe('改写段落');
      expect(inspector.querySelector('.abf-diff-body .del')).toBeNull();
    } else {
      expect(inspector.textContent).not.toMatch(/原稿段落|改写段落|错误基线|错误草稿/);
      expect(inspector.querySelector('[role="status"]')?.textContent).toContain('无法对照');
      expect(inspector.querySelector('.abf-diff')).toBeNull();
    }
    const validTitle = Array.from(host.querySelectorAll<HTMLButtonElement>('.abf-tree-title'))
      .find(button => button.textContent === '可校对修订')!;
    await act(() => validTitle.click());
    expect(inspector.querySelector('.abf-diff')).not.toBeNull();
    expect(inspector.querySelector('[aria-label="章节标题改动"] del')?.textContent).toBe('可校对原稿');
    expect(inspector.querySelector('[aria-label="章节标题改动"] ins')?.textContent).toBe('可校对修订');
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

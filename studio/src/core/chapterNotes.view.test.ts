// @vitest-environment jsdom
import { act, createElement, Fragment, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { PreviewPane } from '../components/PreviewPane';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { chapterNotes } from './chapterNotes';

const chapter = (id: string, ...values: string[]) => ({
  id, title: id, word_count: 0, blocks: values.map(text => ({ kind: 'paragraph' as const, text })),
});
const first = chapter('First', 'First [^1], then [^1]. Unknown [^2]. Conflict [^3].',
  '[^1]: Exact note', '[^3]: Conflicting A', '[^3]: Conflicting B', '[^5]: Unused definition', '[^6]:');
const second = chapter('Second', 'Same number [^1], distinct scope.', '[^1]: Other chapter note');
const book: BookAst = { title: 'Fixture', source_kind: 'txt', total_blocks: 8, word_count: 0, chapters: [first, second] };

it('requires a current explicit chapter, lets definitions jump to either exact repeat, and never edits the draft', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  env.IS_REACT_ACT_ENVIRONMENT = true;
  function Harness() {
    const { ast, loadAst, updateBlockText, resetToOriginal } = useStudio();
    useEffect(() => { loadAst(book); }, [loadAst]);
    return createElement(Fragment, null,
      createElement(PreviewPane),
      createElement('button', { id: 'switch-document', onClick: () => loadAst({ ...book, title: 'Another import', chapters: [second] }) }, 'Other import'),
      createElement('button', { id: 'edit-document', onClick: () => updateBlockText('Second', 1, '[^1]: Edited note') }),
      createElement('button', { id: 'restore-document', onClick: resetToOriginal }),
      createElement('output', null, JSON.stringify(ast?.chapters.map(ch => ch.blocks))),
    );
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const section = () => host.querySelector('[aria-label="\u672c\u7ae0\u6ce8\u91ca\u9884\u89c8"]');
  try {
    await act(() => root.render(createElement(StudioProvider, { children: createElement(Harness) })));
    expect(section()).toBeNull();
    const picker = host.querySelector<HTMLSelectElement>('[aria-label="\u9009\u62e9\u6ce8\u91ca\u7ae0\u8282"]')!;
    expect(picker).not.toBeNull();
    const choose = (value: string) => act(() => {
      picker.value = value;
      picker.dispatchEvent(new Event('change', { bubbles: true }));
    });
    await choose('First');
    expect(section()?.textContent).toContain('Unused definition');
    expect(section()?.textContent).not.toContain('Other chapter note');
    const repeats = [...section()!.querySelectorAll<HTMLButtonElement>('button')].filter(button => button.textContent === '[^1]');
    const reverse = [...section()!.querySelectorAll<HTMLButtonElement>('button')].filter(button => button.textContent?.startsWith('\u524d\u5f80\u5f15\u7528'));
    expect(reverse).toHaveLength(2);
    await act(() => reverse[0].click());
    expect(document.activeElement).toBe(repeats[0]);
    await act(() => reverse[1].click());
    expect(document.activeElement).toBe(repeats[1]);
    await act(() => repeats[1].click());
    expect(section()?.querySelector('[role="region"]')?.textContent).toContain('Exact note');
    expect(JSON.parse(host.querySelector('output')!.textContent!)).toEqual(book.chapters.map(ch => ch.blocks));
    await choose('Second');
    expect(section()?.textContent).not.toContain('Exact note');
    expect(section()?.textContent).toContain('Other chapter note');
    expect(section()?.querySelector('[role="region"]')).toBeNull();
    await act(() => host.querySelector<HTMLButtonElement>('#edit-document')!.click());
    expect(section()).toBeNull();
    expect(picker.value).toBe('');
    await act(() => host.querySelector<HTMLButtonElement>('#restore-document')!.click());
    expect(section()).toBeNull();
    expect(picker.value).toBe('');
    await choose('Second');
    expect(section()?.textContent).toContain('Other chapter note');
    await act(() => host.querySelector<HTMLButtonElement>('#switch-document')!.click());
    expect(section()).toBeNull();
    expect(picker.value).toBe('');
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('holds oversized chapter links rather than offering partial results', () => {
  expect(chapterNotes(chapter('bound', '[^1] '.repeat(101), '[^1]: note'))).toEqual({ status: 'limit' });
});

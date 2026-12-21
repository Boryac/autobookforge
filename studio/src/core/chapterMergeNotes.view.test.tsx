// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { LayoutContext } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { mergeChapterNotes } from './mergeChapterNotes';
import type { BookAst } from '../types';

const chapter = (id: string, ...texts: string[]) => ({
  id, title: id, word_count: 0, blocks: texts.map(text => ({ kind: 'paragraph' as const, text })),
});
const book: BookAst = {
  title: 'Named note fixture', source_kind: 'md', word_count: 0, total_blocks: 4,
  chapters: [chapter('one', 'First [^1].', '[^1] First original note'), chapter('two', 'Second [^1].', '[^1]: Second original note')],
  studio_volumes: [{ id: 'v1', name: 'Volume 1', chapter_ids: ['one', 'two'] }],
};

it('holds a definite collision with no IPC, then directly merges a safe current draft and undoes exact source blocks', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const invoke = vi.spyOn(api, 'structureEdit');
  const adjusted = chapter('two', 'Second [^2].', '[^2]: Second original note');
  function Harness() {
    const { ast, original, setAst, loadAst, setLang } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); }, [loadAst, setLang]);
    return <><LayoutContext /><button onClick={() => ast && setAst({ ...ast, chapters: [ast.chapters[0], adjusted] })}>Supply safe revision</button>
      <output id="draft">{JSON.stringify(ast)}</output><output id="original">{JSON.stringify(original)}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const draft = (): BookAst => JSON.parse(host.querySelector('#draft')!.textContent!);
  const merge = () => act(async () => { (host.querySelectorAll('.ir-chapter .ir-actions button')[3] as HTMLButtonElement).click(); });
  const click = (label: string) => act(async () => { [...host.querySelectorAll('button')].find(b => b.textContent === label)!.click(); });
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    const baseline = host.querySelector('#original')!.textContent;
    const before = draft();
    await merge();
    expect(invoke).not.toHaveBeenCalled();
    expect(host.querySelector('[role=alert]')?.textContent).toContain('Both chapters define note numbers: 1.');
    expect(draft()).toEqual(before);

    await click('Supply safe revision');
    expect(host.querySelector('[role=alert]')).toBeNull();
    await merge();
    for (let i = 0; i < 40 && draft().chapters.length !== 1; i++) await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(draft().chapters[0].blocks).toEqual([...book.chapters[0].blocks, ...adjusted.blocks]);
    expect(draft().studio_volumes?.[0].chapter_ids).toEqual(['one']);
    await click('Undo outline change');
    expect(draft().chapters.map(c => c.blocks)).toEqual([book.chapters[0].blocks, adjusted.blocks]);
    expect(host.querySelector('#original')!.textContent).toBe(baseline);
  } finally {
    await act(async () => { root.unmount(); });
    host.remove();
    invoke.mockRestore();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('holds when merging would create new links in either direction but not for unrelated unresolved notes', () => {
  const left = chapter('L', 'Unresolved [^2].', '[^1]: A');
  const right = chapter('R', 'Unresolved [^1].', '[^2]: B');
  expect(mergeChapterNotes(left, right)).toEqual({ result: 'blocked', collisions: [], leftToRight: [2], rightToLeft: [1] });
  expect(mergeChapterNotes(left, chapter('R', 'Unresolved [^9].'))).toEqual({ result: 'clear' });
});

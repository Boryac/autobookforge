// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioProvider, useStudio } from '../state/store';
import { CommandPalette } from '../components/CommandPalette';
import { api } from '../ipc';
import { mockSearchReplace } from './editing';
import type { BookAst, SearchRequest } from '../types';

const book: BookAst = {
  title: 'Selection fixture', source_kind: 'txt', total_blocks: 3, word_count: 3,
  chapters: ['alpha', 'middle', 'omega'].map(id => ({
    id, title: id, word_count: 1, blocks: [{ kind: 'paragraph', text: `雨🙂原文 ${id}` }],
  })),
};

it('reviews and confirms a chapter set as one undoable change, not the intervening chapter', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const close = vi.fn();
  const search = vi.spyOn(api, 'searchReplace').mockImplementation(async (source, request) => mockSearchReplace(source, request));
  function Harness() {
    const { ast, original, loadAst, setAst, setLang } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); }, [loadAst, setLang]);
    return <><CommandPalette open onClose={close} />
      <button onClick={() => ast && setAst({ ...ast, chapters: [ast.chapters[2], ast.chapters[1], ast.chapters[0]] })}>Reorder draft</button>
      <output id="source">{JSON.stringify(original)}</output><output id="candidate">{JSON.stringify(ast)}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const model = (): BookAst => JSON.parse(host.querySelector('#candidate')!.textContent!);
  const button = (text: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === text);
  const click = async (text: string) => await act(async () => { button(text)!.click(); });
  const choose = (id: string) => act(() => {
    const label = [...host.querySelectorAll('label')].find(node => node.textContent?.trim().endsWith(id));
    label!.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
  });
  const setText = (selector: string, value: string) => act(() => {
    const input = host.querySelector<HTMLInputElement>(selector)!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  const until = async (ready: () => boolean) => {
    for (let i = 0; i < 50 && !ready(); i++) await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    expect(ready()).toBe(true);
  };
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    const original = host.querySelector('#source')!.textContent;
    await click('Selected chapters');
    await click('Replace');
    await setText('#cmd-input', '原文');
    await setText('input[aria-label="Replace with…"]', '改文');
    expect(search).not.toHaveBeenCalled();
    await choose('omega');
    await choose('alpha');
    await until(() => button('Preview replacement (2)')?.disabled === false);
    expect(search.mock.lastCall?.[1].scope_chapter_ids).toEqual(['alpha', 'omega']);
    await click('Preview replacement (2)');
    expect(host.textContent).toContain('Limited to the 2 selected chapters.');
    expect(model().chapters[0].blocks[0].text).toContain('原文');
    await click('Reorder draft');
    expect(button('Confirm replacement')).toBeUndefined();
    expect(host.textContent).toContain('Choose chapters again.');
    await choose('alpha');
    await choose('omega');
    await until(() => button('Preview replacement (2)')?.disabled === false);
    expect(search.mock.lastCall?.[1].scope_chapter_ids).toEqual(['omega', 'alpha']);
    await click('Preview replacement (2)');
    await click('Confirm replacement');
    expect(model().chapters.map(ch => ch.blocks[0].text)).toEqual(['雨🙂改文 omega', '雨🙂原文 middle', '雨🙂改文 alpha']);
    expect(host.querySelector('#source')!.textContent).toBe(original);
    await click('Undo last replacement');
    expect(model().chapters.map(ch => ch.blocks[0].text)).toEqual(['雨🙂原文 omega', '雨🙂原文 middle', '雨🙂原文 alpha']);
  } finally {
    await act(() => root.unmount());
    host.remove();
    search.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

it('browser fallback validates order/identity and holds a cumulative replacement limit', () => {
  const request: SearchRequest = {
    query: '原文', regex: false, case_insensitive: false, scope_chapter_ids: ['alpha', 'omega'],
    replacement: '改文', replace: true,
  };
  for (const scope_chapter_ids of [[], ['omega', 'alpha'], ['alpha', 'alpha'], ['unknown'], Array(101).fill('alpha')]) {
    const report = mockSearchReplace(book, { ...request, scope_chapter_ids });
    expect(report.error).toBeTruthy();
    expect(report.ast).toBeUndefined();
  }
  expect(mockSearchReplace(book, { ...request, scope_chapter: 1 }).error).toBeTruthy();
  const oversized = { ...book, chapters: book.chapters.map((chapter, i) => ({
    ...chapter, blocks: [{ kind: 'paragraph' as const, text: '原文 '.repeat(i === 0 ? 251 : 250) }],
  })) };
  const held = mockSearchReplace(oversized, request);
  expect(held.replacement_hold).toBe('match_limit');
  expect(held.total).toBe(501);
  expect(held.ast).toBeUndefined();
});

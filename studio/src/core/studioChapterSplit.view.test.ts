// @vitest-environment jsdom
import { act, createElement as h, useLayoutEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('previews an authored chapter split, commits one exact draft, undoes intact, and rejects stale confirmation', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const fixture: BookAst = { title: 'Synthetic', source_kind: 'txt', total_blocks: 4, word_count: 0,
    chapters: [{ id: 'c', title: 'Original chapter', word_count: 0, blocks: [
      { kind: 'paragraph', text: '🦉prefix' }, { kind: 'heading', level: 2, text: 'Existing heading' },
      { kind: 'quote', text: 'Second side' }] },
    { id: 'chapter-split-1', title: 'Other chapter', word_count: 0, blocks: [{ kind: 'paragraph', text: 'untouched' }] }] };
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const changes: BookAst[] = [];
  function Harness() {
    const store = useStudio();
    useLayoutEffect(() => { if (store.ast) changes.push(store.ast); }, [store.ast]);
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(fixture) }),
      h('button', { id: 'modify', onClick: () => store.updateBlockText('c', 0, 'manual change') }), h(StudioMode));
  }
  const button = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text);
  const click = (text: string) => button(text)!.click();
  const last = () => changes[changes.length - 1];
  function enter(input: HTMLInputElement, value: string) {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
  async function preview() {
    await act(() => click('拆分当前章'));
    const form = host.querySelector('form[aria-label="拆分当前章"]')!;
    await act(() => {
      const [boundary, title] = form.querySelectorAll<HTMLInputElement>('input');
      enter(boundary, '2'); enter(title, 'Authored new chapter');
    });
    await act(() => { form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = last();
    await preview();
    const read = host.querySelector('section[aria-label="拆章预览"]')?.textContent;
    expect(read).toContain('第 1–1 块');
    expect(read).toContain('原第 2–3 块');
    expect(read).toContain('Existing heading');
    expect(last()).toBe(original);
    await act(() => click('确认拆分章节'));
    expect(changes).toHaveLength(2);
    const result = last();
    expect(result.chapters.map(ch => ch.id)).toEqual(['c', 'chapter-split-2', 'chapter-split-1']);
    expect(result.chapters[1].title).toBe('Authored new chapter');
    expect(result.chapters[0].blocks[0]).toBe(original.chapters[0].blocks[0]);
    expect(result.chapters[1].blocks[0]).toBe(original.chapters[0].blocks[1]);
    expect(result.chapters[1].blocks[1]).toBe(original.chapters[0].blocks[2]);
    expect(result.chapters[2]).toBe(original.chapters[1]);
    expect(result.total_blocks).toBe(original.total_blocks);
    expect(result.word_count).toBe(original.word_count);
    await act(() => click('撤销拆章'));
    expect(last()).toBe(original);
    expect(changes).toHaveLength(3);
    expect(button('撤销拆章')).toBeUndefined();
    await preview();
    const stale = button('确认拆分章节')!;
    await act(() => host.querySelector<HTMLButtonElement>('#modify')!.click());
    await act(() => stale.click());
    expect(last().chapters).toHaveLength(2);
    expect(last().chapters[0].blocks[0].text).toBe('manual change');
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

it('previews adjacent merge only, requires title consent, applies once, undoes once and invalidates old preview', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const originalFixture: BookAst = { title: 'Book', source_kind: 'txt', total_blocks: 3, word_count: 0,
    chapters: [
      { id: 'first', title: 'First', word_count: 0, blocks: [{ kind: 'paragraph', text: 'left body' }] },
      { id: 'second', title: 'Right 🦉', word_count: 0, blocks: [{ kind: 'paragraph', text: 'right body' }] },
      { id: 'third', title: 'Not selected', word_count: 0, blocks: [{ kind: 'paragraph', text: 'untouched' }] },
    ] };
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const changes: BookAst[] = [];
  function Harness() {
    const store = useStudio();
    useLayoutEffect(() => { if (store.ast) changes.push(store.ast); }, [store.ast]);
    return h('div', null,
      h('button', { id: 'seed', onClick: () => store.loadAst(originalFixture) }),
      h('button', { id: 'rename', onClick: () => store.updateChapterTitle('second', 'Changed by author') }),
      h(StudioMode));
  }
  const button = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text);
  const click = (text: string) => button(text)!.click();
  const last = () => changes[changes.length - 1];
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const original = last();
    await act(() => click('预览与下一章合并'));
    const preview = host.querySelector('section[aria-label="合章预览"]')!;
    expect(preview.textContent).toContain('Right 🦉');
    expect(preview.textContent).not.toContain('Not selected');
    expect(preview.textContent).toContain('left body');
    expect(preview.textContent).toContain('right body');
    expect(button('确认合并相邻章节')?.disabled).toBe(true);
    expect(last()).toBe(original);
    await act(() => preview.querySelector<HTMLInputElement>('input[type=checkbox]')!.click());
    await act(() => click('确认合并相邻章节'));
    expect(changes).toHaveLength(2);
    const current = last();
    expect(current.chapters.map(ch => ch.id)).toEqual(['first', 'third']);
    expect(current.chapters[0].blocks[0]).toBe(original.chapters[0].blocks[0]);
    expect(current.chapters[0].blocks[1]).toEqual({ kind: 'heading', level: 2, text: 'Right 🦉' });
    expect(current.chapters[0].blocks[2]).toBe(original.chapters[1].blocks[0]);
    expect(current.chapters[1]).toBe(original.chapters[2]);
    expect(current.total_blocks).toBe(original.total_blocks + 1);
    expect(current.word_count).toBe(original.word_count + 7);
    await act(() => click('撤销合章'));
    expect(last()).toBe(original);
    expect(button('撤销合章')).toBeUndefined();
    await act(() => click('预览与下一章合并'));
    await act(() => host.querySelector<HTMLInputElement>('section[aria-label="合章预览"] input')!.click());
    const stale = button('确认合并相邻章节')!;
    await act(() => host.querySelector<HTMLButtonElement>('#rename')!.click());
    await act(() => stale.click());
    expect(last().chapters.map(ch => ch.title)).toEqual(['First', 'Changed by author', 'Not selected']);
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

it('uses a deterministic heading boundary only as optional guidance and invalidates stale suggestions', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const book: BookAst = { title: 'Synthetic', source_kind: 'txt', total_blocks: 7, word_count: 0,
    chapters: [{ id: 'long', title: 'Long', word_count: 0, blocks: [
      { kind: 'paragraph', text: 'x'.repeat(650) }, { kind: 'heading', level: 2, text: 'Heading' },
      { kind: 'paragraph', text: 'x'.repeat(743) }] },
    ...Array.from({ length: 4 }, (_, i) => ({ id: 'p'+i, title: 'Peer ' + i, word_count: 0,
      blocks: [{ kind: 'paragraph' as const, text: 'x'.repeat(600) }] }))] };
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const state: { ast?: BookAst } = {};
  function Harness() {
    const studio = useStudio();
    state.ast = studio.ast ?? undefined;
    return h('div', null,
      h('button', { id: 'load', onClick: () => studio.loadAst(book) }),
      h('button', { id: 'edit-after', onClick: () => studio.updateBlockText('long', 0, 'now short') }),
      h(StudioMode));
  }
  const button = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text);
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#load')!.click());
    const before = state.ast;
    await act(() => button('检查拆章建议')!.click());
    expect(host.querySelector('[aria-label="拆章建议"]')?.textContent).toContain('Heading');
    expect(state.ast).toBe(before);
    await act(() => button('使用建议边界')!.click());
    const choices = host.querySelectorAll<HTMLInputElement>('[aria-label="拆分当前章"] input');
    expect(choices[0].value).toBe('2');
    expect(choices[1].value).toBe('');
    expect(state.ast).toBe(before);
    expect(button('确认拆分章节')).toBeUndefined();
    await act(() => button('取消拆分')!.click());
    await act(() => button('检查拆章建议')!.click());
    const stale = button('使用建议边界')!;
    await act(() => host.querySelector<HTMLButtonElement>('#edit-after')!.click());
    await act(() => stale.click());
    expect(host.querySelector('[aria-label="拆章建议"]')).toBeNull();
    expect(host.querySelector('form[aria-label="拆分当前章"]')).toBeNull();
    expect(state.ast?.chapters[0].blocks[0].text).toBe('now short');
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

it('opens an authored empty chapter only after review, restores selection on undo, and hides stale placement', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const book: BookAst = { title: 'Synthetic', source_kind: 'txt', word_count: 0, total_blocks: 2,
    chapters: ['First', 'Last'].map(title => ({ id: title, title, word_count: 0,
      blocks: [{ kind: 'paragraph', text: title + ' body' }] })) };
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const changes: BookAst[] = [];
  function Harness() {
    const store = useStudio();
    useLayoutEffect(() => { if (store.ast) changes.push(store.ast); }, [store.ast]);
    return h('div', null,
      h('button', { id: 'load-insert', onClick: () => store.loadAst(book) }),
      h('button', { id: 'options-insert', onClick: () => store.setOptions({ vertical: true }) }),
      h(StudioMode));
  }
  const button = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text);
  const click = (text: string) => button(text)!.click();
  const last = () => changes[changes.length - 1];
  async function preview() {
    await act(() => click('在当前章后插入章节'));
    const form = host.querySelector('form[aria-label="插入空白章节"]')!;
    const field = form.querySelector('input')!;
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field,'New authored chapter');
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(() => { form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#load-insert')!.click());
    const original = last();
    await preview();
    expect(host.querySelector('[aria-label="插章预览"]')?.textContent)
      .toContain('插入到「First」之后，第 2 章');
    expect(last()).toBe(original);
    await act(() => click('确认插入空白章节'));
    expect(changes).toHaveLength(2);
    expect(last().chapters.map(chapter => chapter.title)).toEqual(['First', 'New authored chapter', 'Last']);
    expect(last().chapters[0]).toBe(original.chapters[0]);
    expect(last().chapters[2]).toBe(original.chapters[1]);
    expect(last().chapters[1].blocks).toEqual([]);
    expect(last().total_blocks).toBe(original.total_blocks);
    expect(host.querySelector('.abf-chapter-title')?.textContent).toBe('New authored chapter');
    await act(() => click('撤销插入章节'));
    expect(last()).toBe(original);
    expect(host.querySelector('.abf-chapter-title')?.textContent).toBe('First');
    await preview();
    const detached = button('确认插入空白章节')!;
    await act(() => host.querySelector<HTMLButtonElement>('#options-insert')!.click());
    await act(() => detached.click());
    expect(host.querySelector('[aria-label="插章预览"]')).toBeNull();
    expect(last()).toBe(original);
    expect(changes).toHaveLength(3);
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { App } from '../App';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst, ChapterDto } from '../types';
import { searchStudioDraft } from './studioDraftSearch';

const ch = (id: string, title: string, ...parts: string[]): ChapterDto => ({
  id, title, blocks: parts.map(text => ({ kind: 'paragraph', text })), word_count: 0,
});
const draft = (title: string, ...chapters: ChapterDto[]): BookAst => ({
  title, chapters, total_blocks: 0, word_count: 0, source_kind: 'txt',
});
const first = draft('初稿',
  ch('first', '开章', '单纯段落，没有目标词。'),
  ch('dup', '重复标识甲', '针线不该返回。'),
  ch('dup', '重复标识乙', '针线也不该返回。'),
  ch('last', '后章', '针线：第一处。', '无命中。', '针线：第三处。'));
const replacement = draft('另一稿', ch('first', '新开章', '不应被旧结果带走。'),
  ch('last', '新后章', '新词一。', '新词二。', '新词三。'));

it('searches the loaded draft, focuses one exact later block and withholds stale or ambiguous targets', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const wasAct = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  let astBefore: BookAst | null = null;
  let astAfter: BookAst | null = null;
  function Harness() {
    const { loadAst, setMode, ast } = useStudio();
    astAfter = ast;
    return h('div', null,
      h('button', { id: 'load-first', onClick: () => { loadAst(first); setMode('studio'); } }),
      h('button', { id: 'load-replacement', onClick: () => loadAst(replacement) }),
      h(App));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => { host.querySelector<HTMLButtonElement>('#load-first')!.click(); });
    astBefore = astAfter;
    const frame = host.querySelector('.abf-frame')!;
    const search = host.querySelector<HTMLFormElement>('form[aria-label="查找当前书稿"]');
    expect(search).not.toBeNull();
    const input = search!.querySelector<HTMLInputElement>('input')!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, '针线');
      input.dispatchEvent(new Event('input', { bubbles: true }));
      search!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    });
    const results = () => Array.from(host.querySelectorAll<HTMLButtonElement>('.abf-draft-search-results [data-draft-locate]'));
    expect(results()).toHaveLength(2);
    expect(results().map(button => button.textContent)).not.toEqual(expect.arrayContaining([expect.stringContaining('重复标识')]));
    expect(results()[1].textContent).toContain('第三处');
    await act(async () => { results()[1].click(); });
    expect(frame.querySelector('.abf-chapter-title')?.textContent).toBe('后章');
    expect(frame.querySelectorAll('.abf-chapter')).toHaveLength(1);
    expect(document.activeElement?.textContent).toBe('针线：第三处。');
    expect(astAfter).toBe(astBefore);
    const matchedBlock = document.activeElement as HTMLElement;
    const selectedResult = results()[1];
    await act(async () => {
      matchedBlock.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    });
    expect(document.activeElement).toBe(selectedResult);
    expect(matchedBlock.hasAttribute('tabindex')).toBe(false);
    expect(frame.querySelector('.abf-chapter-title')?.textContent).toBe('后章');

    // A repeated query can reuse the same DOM button, but a previous run must not return to it.
    await act(async () => selectedResult.click());
    expect(document.activeElement).toBe(matchedBlock);
    await act(async () => search!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })));
    expect(results()[1]).toBe(selectedResult);
    await act(async () => {
      matchedBlock.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    });
    expect(document.activeElement).toBe(matchedBlock);

    await act(async () => results()[1].click());
    expect(document.activeElement).toBe(matchedBlock);
    const detached = results()[1];
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, '更换搜索词');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(detached.isConnected).toBe(false);
    await act(async () => {
      matchedBlock.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    });
    expect(document.activeElement).toBe(matchedBlock);
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, '针线');
      input.dispatchEvent(new Event('input', { bubbles: true }));
      search!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    });

    const firstTitle = Array.from(host.querySelectorAll<HTMLButtonElement>('.abf-tree-title'))
      .find(button => button.textContent?.includes('开章'))!;
    await act(async () => { firstTitle.click(); });
    const stale = results()[1];
    const reload = host.querySelector<HTMLButtonElement>('#load-replacement')!;
    await act(async () => {
      reload.focus();
      reload.click();
      stale.click();
    });
    expect(results()).toHaveLength(0);
    expect(frame.querySelector('.abf-chapter-title')?.textContent).toBe('新开章');
    expect(document.activeElement).toBe(reload);
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = wasAct;
  }
});

it('bounds hit count and scans before large literals without splitting snippet surrogate pairs', () => {
  const oversized = draft('扫描上限',ch('one', '有界', '界'.repeat(1_000_000) + '针线'));
  expect(searchStudioDraft(oversized, '针线')).toEqual({ hits: [], limited: true });
  const many = draft('结果上限',ch('one', '有界', ...Array.from({ length: 25 }, () => '针线')));
  const capped = searchStudioDraft(many, '针线');
  expect(capped.hits).toHaveLength(24);
  expect(capped.limited).toBe(true);
  const emoji = draft('字符边界', ch('one', '单章', 'x🌙' + '字'.repeat(21) + '针线' + '字'.repeat(21) + '🌙x'));
  const text = searchStudioDraft(emoji, '针线').hits[0].snippet;
  expect(text).toContain('🌙');
  expect(Array.from(text).every(unit => unit.length > 1 || !(/[\uD800-\uDFFF]/.test(unit)))).toBe(true);
  expect(searchStudioDraft(emoji, ' '.repeat(4))).toEqual({ hits: [], limited: false });
  expect(searchStudioDraft(emoji, 'x'.repeat(81))).toEqual({ hits: [], limited: false });
});
it('previews a literal first match, confirms exactly one, and never replays stale undo', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const fixture: BookAst = { title: 'fixture', source_kind: 'txt', word_count: 0, total_blocks: 2,
    chapters: [{ id: 'c', title: 'chapter', word_count: 0, blocks: [{ kind: 'paragraph', text: 'old old' },
      { kind: 'paragraph', text: 'old untouched' }] }] };
  function Harness() {
    const studio = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => { studio.setMode('studio'); studio.loadAst(fixture); } }),
      h('button', { id: 'intervene', onClick: () => studio.updateBlockText('c', 0, 'new intervening edit') }),
      h('output', { id: 'draft-result' }, studio.ast?.chapters[0].blocks.map(b => b.text).join('|')),
      h(App));
  }
  const click = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text)!.click();
  const shown = () => host.querySelector('#draft-result')?.textContent;
  function enter(input: HTMLInputElement, value: string) {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
  function choose() {
    const form = host.querySelector<HTMLFormElement>('.abf-draft-search')!;
    enter(form.querySelector('input[type=search]')!, 'old');
    form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const preview = async () => {
      await act(choose);
      await act(() => click('替换此块的首处匹配'));
      await act(() => enter(host.querySelector('section[aria-label="预览单处替换"] input')!, 'new'));
      await act(() => click('预览替换'));
    };
    await preview();
    expect(host.querySelector('del')?.textContent).toBe('old');
    expect(host.querySelector('ins')?.textContent).toBe('new');
    expect(shown()).toBe('old old|old untouched');
    await act(() => click('取消替换'));
    expect(shown()).toBe('old old|old untouched');
    await preview();
    await act(() => click('确认这一次替换'));
    expect(shown()).toBe('new old|old untouched');
    await act(() => click('撤销上次单处替换'));
    expect(shown()).toBe('old old|old untouched');
    await preview();
    await act(() => click('确认这一次替换'));
    const stale = [...host.querySelectorAll('button')].find(b => b.textContent === '撤销上次单处替换')!;
    await act(() => host.querySelector<HTMLButtonElement>('#intervene')!.click());
    await act(() => stale.click());
    expect(shown()).toBe('new intervening edit|old untouched');
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

it('searches only explicitly chosen noncontiguous chapters and invalidates old exact hits when scope changes', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const fixture: BookAst = { title: 'scope', source_kind: 'txt', word_count: 0, total_blocks: 3,
    chapters: ['one', 'two', 'three'].map(id => ({ id, title: id, word_count: 0,
      blocks: [{ kind: 'paragraph', text: 'needle in ' + id }] })) };
  const latest: { ast: BookAst | null } = { ast: null };
  function Harness() {
    const studio = useStudio();
    latest.ast = studio.ast;
    return h('div', null,
      h('button', { id: 'scope-load', onClick: () => { studio.loadAst(fixture); studio.setMode('studio'); } }), h(App));
  }
  const form = () => host.querySelector<HTMLFormElement>('.abf-draft-search')!;
  const hits = () => [...form().querySelectorAll<HTMLButtonElement>('[data-draft-locate]')];
  function setScope(ids: string[]) {
    const list = form().querySelector<HTMLSelectElement>('select[multiple]')!;
    for (const option of list.options) option.selected = ids.includes(option.value);
    list.dispatchEvent(new Event('change', { bubbles: true }));
  }
  function submit() { form().dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#scope-load')!.click());
    const original = latest.ast;
    await act(() => {
      const mode = form().querySelector<HTMLSelectElement>('select')!;
      mode.value = 'selected';
      mode.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(form().querySelector<HTMLButtonElement>('button[type=submit]')?.disabled).toBe(true);
    await act(() => setScope(['one', 'three']));
    await act(() => { form().querySelector<HTMLInputElement>('input[type=search]')!.value = 'needle'; submit(); });
    expect(hits().map(button => button.textContent)).toEqual([expect.stringContaining('needle in one'), expect.stringContaining('needle in three')]);
    await act(() => hits()[1].click());
    expect(document.activeElement?.textContent).toBe('needle in three');
    const old = hits()[1];
    await act(() => setScope(['two']));
    expect(hits()).toHaveLength(0);
    await act(() => old.click());
    expect(host.querySelector('.abf-chapter-title')?.textContent).toBe('three');
    await act(submit);
    expect(hits().map(button => button.textContent)).toEqual([expect.stringContaining('needle in two')]);
    expect(latest.ast).toBe(original);
    expect(searchStudioDraft(fixture,'needle',[])).toMatchObject({ hits: [], invalidScope: true });
    expect(searchStudioDraft(fixture,'needle',['one','one'])).toMatchObject({ hits: [], invalidScope: true });
    expect(searchStudioDraft(fixture,'needle',['missing'])).toMatchObject({ hits: [], invalidScope: true });
    expect(searchStudioDraft(fixture,'needle',['three','one']).hits.map(hit => hit.chapterId)).toEqual(['one','three']);
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

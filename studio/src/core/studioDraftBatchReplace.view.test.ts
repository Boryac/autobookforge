// @vitest-environment jsdom
import { act, createElement as h, useLayoutEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { DraftSearch } from '../components/DraftSearch';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('applies two selected exact hits across chapters in one render, undoes together, and rejects non-atomic edits', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const fixture: BookAst = { title: 'batch fixture', source_kind: 'txt', total_blocks: 3, word_count: 0,
    chapters: ['a', 'b', 'c'].map(id => ({ id, title: id, word_count: 0,
      blocks: [{ kind: 'paragraph', text: 'old old' }] })) };
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const renderTexts: string[] = [];
  let reusedRejected = false;
  function Harness() {
    const studio = useStudio();
    const ast = studio.ast;
    useLayoutEffect(() => {
      if (ast) renderTexts.push(ast.chapters.map(c => c.blocks[0].text).join('|'));
    }, [ast]);
    return h('div', null, h('button', { id: 'seed', onClick: () => studio.loadAst(fixture) }),
      h('button', { id: 'race', onClick: () => studio.updateBlockText('b', 0, 'user edit') }),
      h('button', { id: 'duplicate', onClick: () => {
        const block = ast!.chapters[0].blocks[0];
        const edit = { chapterId: 'a', blockIndex: 0, block, text: 'wrong' };
        reusedRejected = studio.commitDraftBlockBatch(ast!, [edit, edit]) === null &&
          studio.commitDraftBlockBatch(ast!, [edit, { ...edit, chapterId: 'b' }]) === null;
      } }),
      ast ? h(DraftSearch, { source: ast, captureRevision: studio.captureStudioBuild, onSelect: () => {} }) : null);
  }
  const click = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text)!.click();
  const last = () => renderTexts[renderTexts.length - 1];
  function enter(input: HTMLInputElement, value: string) {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const preview = async () => {
      await act(() => {
        const form = host.querySelector<HTMLFormElement>('form')!;
        enter(form.querySelector('input[type=search]')!, 'old');
        form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
      });
      await act(() => {
        const check = host.querySelectorAll<HTMLInputElement>('input[type=checkbox]');
        check[0].click(); check[1].click();
        enter(host.querySelector<HTMLInputElement>('fieldset input:not([type=checkbox])')!, 'new');
      });
      await act(() => click('预览所选替换'));
    };
    await preview();
    expect(host.querySelectorAll('[aria-label="批量替换预览"] li')).toHaveLength(2);
    expect(last()).toBe('old old|old old|old old');
    await act(() => click('确认所选替换'));
    expect(renderTexts).toEqual(['old old|old old|old old', 'new old|new old|old old']);
    await act(() => click('撤销整批替换'));
    expect(renderTexts).toEqual(['old old|old old|old old', 'new old|new old|old old', 'old old|old old|old old']);
    await act(() => host.querySelector<HTMLButtonElement>('#duplicate')!.click());
    expect(reusedRejected).toBe(true);
    expect(renderTexts).toHaveLength(3);
    await preview();
    const stale = [...host.querySelectorAll('button')].find(b => b.textContent === '确认所选替换')!;
    await act(() => host.querySelector<HTMLButtonElement>('#race')!.click());
    await act(() => stale.click());
    expect(last()).toBe('old old|user edit|old old');
  } finally {
    await act(() => root.unmount()); host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

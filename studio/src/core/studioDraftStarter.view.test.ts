// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('only creates an authored blank draft after confirmation and lets the author append and undo a real paragraph', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const latest: { ast: BookAst | null; dirty: boolean } = { ast: null, dirty: false };
  function Harness() {
    const store = useStudio();
    latest.ast = store.ast;
    latest.dirty = store.dirty;
    return h('div', null, h('button', { id: 'studio', onClick: () => store.setMode('studio') }), h(StudioMode));
  }
  const click = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text)!.click();
  function enter(input: HTMLInputElement | HTMLTextAreaElement, value: string) {
    const type = input instanceof HTMLInputElement ? HTMLInputElement : HTMLTextAreaElement;
    Object.getOwnPropertyDescriptor(type.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
  async function stage(title: string, chapterTitle: string) {
    await act(() => click('新建空白稿件'));
    const form = host.querySelector('form[aria-label="新建空白稿件"]')!;
    const [name, author, language, chapter] = form.querySelectorAll<HTMLInputElement>('input');
    await act(() => { enter(name,title); enter(author,' Author '); enter(language,'en-us'); enter(chapter,chapterTitle); });
    await act(() => { form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
  }
  async function append(text: string) {
    await act(() => click('在章末新增段落'));
    const form = host.querySelector('form[aria-label="新增段落"]')!;
    await act(() => enter(form.querySelector('textarea')!,text));
    await act(() => { form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#studio')!.click());
    await stage(' My book ',' First chapter ');
    expect(latest.ast).toBeNull();
    expect(host.querySelector('[aria-label="空白稿件预览"]')?.textContent).toContain('正文为空');
    await act(() => click('确认新建空白稿件'));
    const initial = latest.ast!;
    expect(initial).toMatchObject({ title: 'My book', author: 'Author', language: 'en-US', source_kind: 'studio',
      total_blocks: 0, word_count: 0, chapters: [{ title: 'First chapter', blocks: [] }] });
    expect(host.textContent).toContain('在 Studio 新建（未从源文件读取）');
    expect(latest.dirty).toBe(false);
    const text = '  作者原文 🦉  ';
    await append(text);
    expect(latest.ast?.chapters[0].blocks).toEqual([{ kind: 'paragraph', text }]);
    expect(latest.ast?.word_count).toBe(Array.from(text).length);
    expect(latest.dirty).toBe(true);
    await act(() => click('撤销新增段落'));
    expect(latest.ast).toBe(initial);
    expect(latest.dirty).toBe(false);
    await append(text);
    const current = latest.ast;
    await stage('New book','New first chapter');
    expect(host.textContent).toContain('当前稿件有未保存的编辑');
    expect(latest.ast).toBe(current);
    await act(() => click('取消新建稿件'));
    expect(latest.ast).toBe(current);
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});

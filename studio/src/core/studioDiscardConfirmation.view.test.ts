// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

function manuscript(title: string, text: string): BookAst {
  return {
    title, source_kind: 'txt', word_count: 0, total_blocks: 1,
    chapters: [{ id: 'chapter', title: '第一章', word_count: 0, blocks: [{ kind: 'paragraph', text }] }],
  };
}

it.each(['cancel', 'confirm', 'replace', 'edit'] as const)('requires fresh, explicit confirmation before discarding: %s', async scenario => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness() {
    const { loadAst, setAst, setMode, ast } = useStudio();
    return h('div', null,
      h('button', { id: 'load', onClick: () => { loadAst(manuscript('原书', '原文')); setMode('studio'); } }),
      h('button', { id: 'replace', onClick: () => loadAst(manuscript('新稿', '新稿仍保留')) }),
      h('button', { id: 'edit', onClick: () => setAst(manuscript('原书', '更新的未保存修改')) }),
      h(StudioMode),
      h('output', { id: 'draft' }, ast?.chapters[0]?.blocks[0]?.text));
  }
  const click = (target: HTMLButtonElement) => act(async () => { target.click(); });
  const button = (text: string) => [...host.querySelectorAll<HTMLButtonElement>('button')].find(el => el.textContent === text);
  const currentText = () => host.querySelector('#draft')?.textContent;
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await click(host.querySelector<HTMLButtonElement>('#load')!);
    await click(host.querySelector<HTMLButtonElement>('.abf-tree-text')!);
    const textarea = host.querySelector<HTMLTextAreaElement>('.abf-tree-edit')!;
    textarea.value = '未保存修改';
    await act(async () => { textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })); });
    expect(currentText()).toBe('未保存修改');
    await click(button('还原原文')!);
    expect(currentText()).toBe('未保存修改');
    const confirm = button('确认还原')!;
    expect(confirm).toBeTruthy();
    if (scenario === 'cancel') {
      await click(button('取消')!);
      expect(currentText()).toBe('未保存修改');
    } else if (scenario === 'confirm') {
      await click(confirm);
      expect(currentText()).toBe('原文');
    } else {
      await act(async () => {
        host.querySelector<HTMLButtonElement>(scenario === 'replace' ? '#replace' : '#edit')!.click();
        confirm.click();
      });
      expect(currentText()).toBe(scenario === 'replace' ? '新稿仍保留' : '更新的未保存修改');
    }
    expect(button('确认还原')).toBeUndefined();
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { App } from '../App';
import { api } from '../ipc';
import { BUILTIN_SAMPLE } from '../samples';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

function manuscript(title: string, text: string): BookAst {
  return {
    title, source_kind: 'txt', word_count: 0, total_blocks: 1,
    chapters: [{ id: 'chapter', title: '第一章', word_count: 0, blocks: [{ kind: 'paragraph', text }] }],
  };
}

it.each(['clean', 'cancel', 'confirm', 'path changed', 'draft changed'] as const)(
  'Quick import protects only the exact dirty draft and its selected path: %s', async scenario => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const previous = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValue(manuscript('新稿', '新稿正文'));
    function Harness() {
      const { loadAst, setAst, setMode, ast } = useStudio();
      return h('div', null,
        h('button', { id: 'seed', onClick: () => { loadAst(manuscript('原稿', '原文')); setMode('studio'); } }),
        h('button', { id: 'update', onClick: () => setAst(manuscript('原稿', '更新的未保存修改')) }),
        h(App),
        h('output', { id: 'draft' }, ast?.chapters[0]?.blocks[0]?.text));
    }
    const click = (target: HTMLButtonElement | HTMLInputElement) => act(async () => { target.click(); });
    const button = (text: string) => [...host.querySelectorAll<HTMLButtonElement>('.abf-quick button')]
      .find(el => el.textContent === text);
    const draft = () => host.querySelector('#draft')?.textContent;
    try {
      await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
      await click(host.querySelector<HTMLButtonElement>('#seed')!);
      if (scenario !== 'clean') {
        await click(host.querySelector<HTMLButtonElement>('.abf-tree-text')!);
        const textarea = host.querySelector<HTMLTextAreaElement>('.abf-tree-edit')!;
        textarea.value = '未保存修改';
        await act(async () => { textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })); });
      }
      await click(host.querySelectorAll<HTMLButtonElement>('.abf-modes button')[0]);
      const primary = host.querySelector<HTMLButtonElement>('.abf-quick button.primary')!;
      await click(primary);
      if (scenario === 'clean') {
        expect(ingest.mock.calls).toEqual([[BUILTIN_SAMPLE.source]]);
        expect(draft()).toBe('新稿正文');
        return;
      }
      expect(ingest).not.toHaveBeenCalled();
      expect(draft()).toBe('未保存修改');
      const cancel = button('取消')!;
      const confirm = button('确认导入')!;
      expect(confirm).toBeTruthy();
      expect(document.activeElement).toBe(cancel);
      if (scenario === 'cancel') {
        await click(cancel);
        expect(ingest).not.toHaveBeenCalled();
        expect(draft()).toBe('未保存修改');
      } else if (scenario === 'confirm') {
        await click(confirm);
        expect(ingest.mock.calls).toEqual([[BUILTIN_SAMPLE.source]]);
        expect(draft()).toBe('新稿正文');
      } else {
        await act(async () => {
          if (scenario === 'path changed') {
            const path = host.querySelector<HTMLInputElement>('.abf-quick input.abf-input')!;
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(path, 'C:/fixtures/other.txt');
            path.dispatchEvent(new Event('input', { bubbles: true }));
          }
          else host.querySelector<HTMLButtonElement>('#update')!.click();
          confirm.click();
        });
        expect(ingest).not.toHaveBeenCalled();
        expect(draft()).toBe(scenario === 'path changed' ? '未保存修改' : '更新的未保存修改');
      }
      expect(button('确认导入')).toBeUndefined();
    } finally {
      await act(() => root.unmount());
      host.remove();
      vi.restoreAllMocks();
      env.IS_REACT_ACT_ENVIRONMENT = previous;
    }
  },
);

// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio, type StudioState } from '../state/store';
import type { BookAst } from '../types';

const originalText = '🌙山路,转弯';
const expectedText = '🌙山路，转弯';

function fixture(): BookAst {
  return {
    title: '原书名', author: '原署名', source_kind: 'txt', total_blocks: 2, word_count: 0,
    chapters: [{ id: 'chapter', title: '雨夜', word_count: 0, blocks: [
      { kind: 'paragraph', text: originalText },
      { kind: 'paragraph', text: originalText },
    ] }],
  };
}

it.each(['confirm', 'undo', 'stale undo', 'revision undo', 'cancel', 'new draft', 'dirty edit', 'reorder', 'ambiguous chapter'] as const)(
  'only explicitly confirms a single current punctuation location: %s', async action => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const saved = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    let state!: StudioState;
    function Harness() {
      state = useStudio();
      return state.mode === 'studio' ? h(StudioMode) : null;
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const button = (within: ParentNode, label: string) =>
      [...within.querySelectorAll<HTMLButtonElement>('button')].find(b => b.textContent?.trim() === label);
    const preview = () => host.querySelector('[aria-label="标点修改预览"]');
    const blocks = () => state.ast!.chapters[0].blocks.map(b => b.text);
    try {
      await act(async () => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(async () => { state.setMode('studio'); state.loadAst(fixture()); });
      await act(async () => { state.setAst({ ...state.ast!, title: '未保存书名', author: '未保存署名' }); });
      await act(async () => button(host, '检查中文标点')!.click());
      const rows = [...host.querySelectorAll('[aria-label="中文标点建议"] li')];
      expect(rows).toHaveLength(2);
      expect(rows[1].textContent).toContain('第 2 块 / 字符 4');
      const open = button(rows[1], '预览此处');
      expect(open, 'specific row exposes a preview, not direct apply').toBeDefined();
      await act(async () => open!.click());
      expect(preview()?.textContent).toContain(', → ，');
      expect(blocks()).toEqual([originalText, originalText]);
      expect(state.ast?.title).toBe('未保存书名');
      const confirm = button(preview()!, '确认修改')!;
      if (action === 'cancel') {
        await act(async () => button(preview()!, '取消预览')!.click());
        expect(preview()).toBeNull();
      } else {
        // Hold the previous button through same-batch mutations: safety cannot rely on
        // React first hiding it, or on comparison by repeated text.
        await act(async () => {
          if (action === 'new draft') state.loadAst({ ...fixture(), title: '另一草稿' });
          if (action === 'dirty edit') state.setAst({ ...state.ast!, title: '最新手工改动' });
          if (action === 'reorder') {
            const ch = state.ast!.chapters[0];
            state.setAst({ ...state.ast!, chapters: [{ ...ch, blocks: [...ch.blocks].reverse() }] });
          }
          if (action === 'ambiguous chapter') {
            const ch = state.ast!.chapters[0];
            state.setAst({ ...state.ast!, chapters: [ch, { ...ch, title: '重复 ID' }] });
          }
          confirm.click();
        });
      }
      const applied = action === 'confirm' || action === 'undo' || action === 'stale undo' || action === 'revision undo';
      expect(blocks()).toEqual([originalText, applied ? expectedText : originalText]);
      if (action === 'undo' || action === 'stale undo' || action === 'revision undo') {
        const undo = button(host, '撤销此处标点修改');
        expect(undo).toBeDefined();
        await act(async () => {
          if (action === 'stale undo') {
            const changed = state.ast!;
            state.loadAst({
              ...changed,
              chapters: changed.chapters.map(ch => ({ ...ch, blocks: ch.blocks.map(block => ({ ...block })) })),
            });
          }
          if (action === 'revision undo') state.setOptions({ commercial: true });
          undo!.click();
        });
        expect(blocks()).toEqual([originalText, action === 'undo' ? originalText : expectedText]);
        expect(button(host, '撤销此处标点修改')).toBeUndefined();
      } else if (!applied) {
        expect(button(host, '撤销此处标点修改')).toBeUndefined();
      }
      expect(state.ast?.title).toBe(action === 'new draft' ? '另一草稿'
        : action === 'dirty edit' ? '最新手工改动' : '未保存书名');
      expect(state.ast?.author).toBe(action === 'new draft' ? '原署名' : '未保存署名');
      expect(state.original?.chapters[0].blocks[1].text).toBe(action === 'stale undo' ? expectedText : originalText);
      if(action === 'ambiguous chapter') {
        expect(state.ast?.chapters[1].blocks[1].text).toBe(originalText);
      }
    } finally {
      await act(async () => root.unmount());
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = saved;
    }
  },
);

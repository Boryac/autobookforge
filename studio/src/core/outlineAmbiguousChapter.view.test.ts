// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { OutlineTree } from '../components/OutlineTree';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('keeps ambiguous chapter rows readable and inert while safely selecting a unique one', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const onSelect = vi.fn();
  const errors = vi.spyOn(console, 'error').mockImplementation(() => {});
  const warnings = vi.spyOn(console, 'warn').mockImplementation(() => {});
  const chapter = (id: string, title: string): BookAst['chapters'][number] => ({
    id, title, word_count: 0, blocks: [{ kind: 'paragraph', text: title + '正文' }],
  });
  const manuscript: BookAst = {
    title: '大纲验证', source_kind: 'txt', word_count: 0, total_blocks: 5,
    chapters: [
      chapter('first', '甲章'), chapter('duplicate', '同 ID 的甲'), chapter('duplicate', '同 ID 的乙'),
      chapter('', '标识缺失'), chapter('last', '末章'),
    ],
  };
  function Harness() {
    const { loadAst } = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => loadAst(manuscript) }),
      h(OutlineTree, { selectedId: 'duplicate', onSelect }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const rows = [...host.querySelectorAll('.abf-tree-chapter')];
    expect(rows).toHaveLength(5);
    expect(rows[1].textContent).toContain('同 ID 的甲');
    expect(rows[2].textContent).toContain('同 ID 的乙');
    expect(rows[3].textContent).toContain('标识缺失');
    for (const row of rows.slice(1, 4)) {
      expect(row.textContent).toContain('无法选择或编辑');
      expect(row.querySelector('button, input, textarea')).toBeNull();
      expect(row.classList.contains('selected')).toBe(false);
    }
    await act(async () => rows[4].querySelector<HTMLButtonElement>('.abf-tree-title')!.click());
    expect(onSelect.mock.calls).toEqual([['last']]);
    const errorsAndWarnings = [...errors.mock.calls, ...warnings.mock.calls].flat().join(' ');
    expect(errorsAndWarnings).not.toContain('same key');
  } finally {
    await act(() => root.unmount());
    host.remove();
    errors.mockRestore();
    warnings.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

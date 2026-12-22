// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioProvider, useStudio } from '../state/store';
import { OverviewCanvas } from '../components/views/Overview';
import { LayoutCanvas } from '../components/views/LayoutStudio';
import type { BookAst, BookBiReport } from '../types';
import { api } from '../ipc';
import type { EntityIndex } from './entities';

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const sample: BookAst = {
  title: 'Fixture', source_kind: 'txt', total_blocks: 1, word_count: 3,
  chapters: [{ id: 'stable', title: 'Chapter', blocks: [{ kind: 'paragraph', text: '😀 术语段' }], word_count: 3 }],
};
const mockReport: BookBiReport & { entity_index: EntityIndex } = {
  title: 'Fixture', chapters: [], total_chars: 3, total_paragraphs: 1, dialogue_ratio: 0, readability: 70, rhythm: 'sample',
  repeated_paragraphs: [], suggestions: [],
  entity_index: {
    entries: [
      { id: 'a', kind: 'term', label: '候选甲', aliases: [], chapter_ids: [], confirmed_by_dictionary: false },
      { id: 'b', kind: 'term', label: '候选乙', aliases: [], chapter_ids: [], confirmed_by_dictionary: false },
    ],
    mentions: [
      { anchor: { chapter_id: 'stable', chapter_index: 0, block_index: 0 }, start_utf16: 3, end_utf16: 5, surface: '术语', candidate_ids: ['a','b'] },
    ],
    truncated: false,
  },
};

function Harness() {
  const { view, loadAst } = useStudio();
  useEffect(() => { loadAst(sample); }, [loadAst]);
  return view === 'layout' ? <LayoutCanvas /> : <OverviewCanvas />;
}

it('navigates from the entity index to the exact source mention and back without choosing an ambiguous identity', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const call = vi.spyOn(api, 'bookBi').mockResolvedValue(mockReport);
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (prefix: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim().startsWith(prefix))!;
  async function waitFor(check: () => boolean) {
    for (let attempt = 0; attempt < 60; attempt++) {
      if (check()) return;
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(check()).toBe(true);
  }
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    await waitFor(() => Boolean(button('查看原文')));
    expect(element.textContent).toContain('多个候选');
    await act(() => button('查看原文').click());
    expect(element.querySelector('[aria-label="原文提及"] mark')?.textContent).toBe('术语');
    expect(element.querySelector('[aria-label="原文提及"]')?.textContent).toContain('候选甲 / 候选乙');
    await act(async () => { button('返回索引条目').click(); });
    await waitFor(() => Boolean(button('查看原文')));
    expect(element.querySelector('[aria-label="术语与人物索引"] select') as HTMLSelectElement).toHaveProperty('value', 'a');
  } finally {
    await act(() => root.unmount());
    call.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

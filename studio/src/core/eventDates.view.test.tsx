// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { OverviewCanvas } from '../components/views/Overview';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

it('shows only exact current authored date conflicts, with malformed and partial evidence state', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const marker = '\u3010\u4e8b\u4ef6\u65e5\u671f\u3011 arrival | ';
  const blocks = ['2024-02-29', '2024-03-01', 'not a date'].map(date => ({ kind: 'paragraph' as const, text: marker + date }));
  const book: BookAst = { title: 'Fixture', source_kind: 'txt', word_count: 3, total_blocks: 3,
    chapters: [{ id: 'stable', title: 'Chapter', word_count: 3, blocks }] };
  const anchor = (block_index: number) => ({ chapter_id: 'stable', chapter_index: 0, block_index });
  const start = new TextEncoder().encode(marker).length;
  const claim = (block: number, month: number, day: number, end = start + 10) => ({
    day: { year: 2024, month, day }, anchor: anchor(block), date_span: { start, end },
  });
  const report = {
    title: 'Fixture', chapters: [], total_chars: 0, total_paragraphs: 0, dialogue_ratio: 0, readability: 0, rhythm: '',
    repeated_paragraphs: [], suggestions: [],
    editorial: {
      characters: [], cooccurrences: [], timeline: [], scenes: [], foreshadowing: [], terms: [], watch_hits: [], structure: [], mood: [],
      event_dates: { valid_markers: 2, invalid_markers: [anchor(2)], conflicts: [
        { event_id: 'arrival', claims: [claim(0, 2, 29), claim(1, 3, 1), claim(1, 3, 12)] },
      ], truncated: true },
    },
  };
  const call = vi.spyOn(api, 'bookBi').mockResolvedValue(report);
  function Harness() {
    const { ast, loadAst, setLang } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); }, [loadAst, setLang]);
    return <><OverviewCanvas /><button onClick={() => loadAst({ ...book, chapters: [] })}>Switch draft</button>
      <output id="date-source">{ast?.chapters[0]?.blocks[0].text}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const panel = () => host.querySelector('[aria-label="Authored event dates"]');
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    expect(panel()).not.toBeNull();
    expect(panel()?.textContent).toContain('2024-02-29');
    expect(panel()?.textContent).toContain('2024-03-01');
    expect(panel()?.textContent).not.toContain('2024-03-12');
    expect(panel()?.textContent).toContain('Chapter 1 / block 2');
    expect(panel()?.textContent).toContain('Malformed declarations reported: 1');
    expect(panel()?.textContent).toContain('partial');
    expect(panel()?.textContent).toContain('could not be verified');
    expect(host.querySelector('#date-source')?.textContent).toBe(blocks[0].text);
    await act(async () => {
      [...host.querySelectorAll('button')].find(button => button.textContent === 'Switch draft')!.click();
    });
    expect(panel()?.textContent).not.toContain('2024-02-29');
  } finally {
    await act(() => root.unmount());
    call.mockRestore();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

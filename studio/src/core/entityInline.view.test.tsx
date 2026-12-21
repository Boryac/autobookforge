// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { EntityIndexView } from '../components/views/EntityIndexView';
import { LayoutCanvas } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import type { EntityIndex } from './entities';
import type { BookAst } from '../types';

it('lands on the exact authored occurrence in the simulated chapter and links back to its index', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const paragraphs = ['Term on the first page ' + 'A'.repeat(1600), 'B'.repeat(1600), 'C'.repeat(1600), 'Term then Term'];
  const book: BookAst = { title: 'Reference fixture', source_kind: 'txt', word_count: 0, total_blocks: paragraphs.length,
    chapters: [{ id: 'target', title: 'Chapter', word_count: 0, blocks: paragraphs.map(text => ({ kind: 'paragraph', text })) }] };
  const finder: EntityIndex = {
    entries: [{ id: 'term', kind: 'term', chapter_ids: ['target'], aliases: [], label: 'Term', confirmed_by_dictionary: true }],
    mentions: [{ anchor: { chapter_id: 'target', chapter_index: 0, block_index: 3 },
      start_utf16: 10, end_utf16: 14, surface: 'Term', candidate_ids: ['term'] }],
    truncated: false,
  };
  function Harness() {
    const { ast, view, loadAst, setAst, setLang, setLayout } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); setLayout({ device: 'kindle' }); }, [loadAst, setLang, setLayout]);
    return <>
      {view === 'layout' ? <LayoutCanvas /> : <EntityIndexView index={finder} />}
      <button onClick={() => ast && setAst({ ...ast, title: 'New draft revision' })}>Change draft</button>
      <output>{JSON.stringify(ast?.chapters[0].blocks.map(b => b.text))}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const click = async (label: string) => {
    const button = [...host.querySelectorAll('button')].find(node => node.textContent?.trim().startsWith(label));
    expect(button).toBeTruthy();
    await act(() => button!.click());
  };
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await click('View source');
    const inline = host.querySelector('#book-spread p button[data-entity-mention]')!;
    expect(inline?.textContent).toBe('Term');
    expect(inline.parentElement?.textContent).toBe('Term then Term');
    expect(inline.previousSibling?.textContent).toContain('then ');
    expect(host.querySelectorAll('#book-spread mark')).toHaveLength(1);
    await act(() => (inline as HTMLButtonElement).click());
    expect(host.querySelector('[aria-label="Term and character index"]')).toBeTruthy();
    await click('View source');
    await click('Change draft');
    expect(host.querySelector('#book-spread mark')).toBeNull();
    expect(JSON.parse(host.querySelector('output')!.textContent!)).toEqual(paragraphs);
  } finally {
    await act(() => root.unmount());
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

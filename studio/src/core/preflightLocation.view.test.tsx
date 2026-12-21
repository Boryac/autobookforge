// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { PreflightCanvas } from '../components/views/Preflight';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { api } from '../ipc';
import { computePreflight } from './preflight';
import { findReplacementLocations } from './replacementLocations';

const fixture = (text: string): BookAst => ({
  title: 'Location fixture', source_kind: 'txt', total_blocks: 1, word_count: 1,
  chapters: [{ id: 'stable-chapter', title: 'Known chapter', word_count: 1, blocks: [{ kind: 'paragraph', text }] }],
});

it('locates the exact blocking character of the current draft through Preflight, never edits, and clears stale context', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const checked = vi.spyOn(api, 'preflight').mockImplementation(async (ast, options) => computePreflight(ast, options));
  const base = fixture('\u{1F600}\uFFFD first edition');
  function Harness() {
    const { ast, loadAst, setLang, setAst } = useStudio();
    useEffect(() => { loadAst(base); setLang('en'); }, [loadAst, setLang]);
    return <><PreflightCanvas /><button onClick={() => setAst(fixture('Different \uFFFD edition'))}>Change revision</button>
      <output id="draft-bytes">{ast?.chapters[0].blocks[0].text}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const click = (label: string) => act(async () => {
    [...host.querySelectorAll('button')].find(b => b.textContent === label)!.click();
  });
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    expect(host.querySelectorAll('mark')).toHaveLength(0);
    await click('Inspect replacement character locations');
    expect(host.querySelector('mark')?.textContent).toBe('\uFFFD');
    expect(host.textContent).toContain('Chapter 1 · Block 1 · Character 2: Known chapter (stable-chapter)');
    expect(host.querySelector('#draft-bytes')?.textContent).toBe(base.chapters[0].blocks[0].text);
    await click('Change revision');
    expect(host.querySelectorAll('mark')).toHaveLength(0);
    await click('Inspect replacement character locations');
    expect(host.textContent).toContain('Character 11');
    expect(host.textContent).not.toContain('first edition');
  } finally {
    await act(async () => { root.unmount(); });
    checked.mockRestore();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
    host.remove();
  }
});

it('counts all replacement characters within the scan budget, with at most twenty contexts', () => {
  expect(findReplacementLocations(fixture('\uFFFD'.repeat(21)))).toMatchObject({ limited: false, total: 21 });
  const result = findReplacementLocations(fixture('\uFFFD'.repeat(21)));
  expect(result.limited ? -1 : result.locations.length).toBe(20);
  expect(findReplacementLocations(fixture('x'.repeat(2_000_001)))).toEqual({ limited: true });
});

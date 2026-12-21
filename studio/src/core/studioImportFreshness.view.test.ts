// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { SAMPLE_FILES } from '../samples';
import type { BookAst } from '../types';

const draft = (title: string): BookAst =>
  ({ title, source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] });
const staleBook = draft('Old sample response');
const replacement = draft('New current draft');

it.each(['unchanged', 'export options changed', 'sample changed', 'draft replaced', 'mode switched', 'stale rejection', 'busy replaced', 'current rejection'] as const)(
  'only applies a Studio sample import to its original context: %s', async scenario => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prior = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    let resolveImport!: (book: BookAst) => void;
    let rejectImport!: (error: Error) => void;
    const ingest = vi.spyOn(api, 'ingestBook').mockImplementation(
      () => new Promise((resolve, reject) => { resolveImport = resolve; rejectImport = reject; }),
    );

    function Harness() {
      const { mode, setMode, loadAst, ast, original, busy, setBusy, setOptions, setError, error } = useStudio();
      return h('div', null,
        h('button', { id: 'studio', onClick: () => setMode('studio') }, 'Studio'),
        h('button', { id: 'quick', onClick: () => setMode('quick') }, 'Quick'),
        h('button', { id: 'replace', onClick: () => {
          loadAst(replacement);
          setError('Current context message');
        } }, 'Replace draft'),
        h('button', { id: 'options', onClick: () => setOptions({ out_dir: 'example-option-change' }) }, 'Options'),
        h('button', { id: 'busy', onClick: () => setBusy(true) }, 'New task'),
        mode === 'studio' && h(StudioMode),
        h('output', { id: 'title' }, ast?.title),
        h('output', { id: 'original' }, original?.title),
        h('output', { id: 'loading' }, String(busy)),
        h('output', { id: 'error' }, error),
      );
    }

    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const click = (selector: string) => host.querySelector<HTMLButtonElement>(selector)!.click();
    const value = (id: string) => host.querySelector('#' + id)?.textContent;
    try {
      await act(async () => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(async () => click('#studio'));
      expect(value('title')).toBe('');
      await act(async () => click('.abf-inline-form button.primary'));
      expect(ingest).toHaveBeenCalledTimes(1);
      expect(ingest).toHaveBeenCalledWith(SAMPLE_FILES[0].path);
      expect(value('loading')).toBe('true');

      await act(async () => {
        if (scenario === 'mode switched' || scenario === 'stale rejection') click('#quick');
        if (scenario === 'draft replaced' || scenario === 'mode switched' || scenario === 'stale rejection' || scenario === 'busy replaced') click('#replace');
        if (scenario === 'busy replaced') click('#busy');
        if (scenario === 'export options changed') click('#options');
        if (scenario === 'sample changed') {
          const select = host.querySelector<HTMLSelectElement>('.abf-inline-form select')!;
          select.value = SAMPLE_FILES[1].path;
          select.dispatchEvent(new Event('change', { bubbles: true }));
        }
        if (scenario === 'stale rejection' || scenario === 'current rejection') {
          rejectImport(new Error('Import error'));
        } else resolveImport(staleBook);
      });
      const usesReplacement = ['draft replaced', 'mode switched', 'stale rejection', 'busy replaced'].includes(scenario);
      const title = usesReplacement ? replacement.title : scenario === 'sample changed' || scenario === 'current rejection' ? '' : staleBook.title;
      expect(value('title')).toBe(title);
      expect(value('original')).toBe(title);
      expect(value('error')).toBe(usesReplacement ? 'Current context message' : scenario === 'current rejection' ? '导入失败：Import error' : '');
      expect(value('loading')).toBe(scenario === 'busy replaced' ? 'true' : 'false');
    } finally {
      await act(async () => root.unmount());
      ingest.mockRestore();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    }
  },
);

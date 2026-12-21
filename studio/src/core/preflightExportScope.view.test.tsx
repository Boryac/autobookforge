// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { PreflightCanvas } from '../components/views/Preflight';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst, BuildReportDto } from '../types';

vi.mock('../ipc', async original => ({ ...await original<typeof import('../ipc')>(), isTauri: () => true }));

const book: BookAst = { title: 'Export scope', source_kind: 'txt', chapters: [], total_blocks: 0, word_count: 0 };
const built = (output_dir: string): BuildReportDto => ({
  output_dir, book_title: book.title, chapters: 0, blocks: 0, cache_hit: false, changed_chapters: 0, artworks: [],
  elapsed_ms: 26, cost_tier: 'L0', estimated_cost_micros: 0, local_quality: {
    workflow_version: 'fixture', bounded_skips: 0, normalization_count: 0, preflight_warning_count: 0,
    designed_chapters: 0, epub_editorial: true, pdf_standard_layout: false,
  },
});

it('uses a derived folder only for matching current inputs and rejects an old import completion', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  let finish!: (report: BuildReportDto) => void;
  const build = vi.spyOn(api, 'buildFromAst')
    .mockResolvedValueOnce(built('initial-derived'))
    .mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const history = vi.spyOn(api, 'exportHistory').mockResolvedValue([]);
  const pf = vi.spyOn(api, 'preflight').mockResolvedValue({ ready: true, checks: [], summary: { ok: 0, warns: 0, errors: 0 } });
  function Harness() {
    const { loadAst, setLang, setOptions, build, report, currentExportReport } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); setOptions({ local_quality: true, out_dir: 'initial-root' }); }, [loadAst, setLang, setOptions]);
    return <><PreflightCanvas /><button onClick={() => void build()}>Build fixture</button>
      <button onClick={() => setOptions({ out_dir: 'second-root' })}>Change settings</button>
      <button onClick={() => setOptions({ out_dir: 'third-root' })}>Change settings again</button>
      <button onClick={() => loadAst({ ...book, title: 'New import' })}>Import other book</button>
      <output id="historical">{report?.output_dir}</output><output id="current">{currentExportReport?.output_dir}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const click = (label: string) => act(async () => {
    [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label)!.click();
  });
  const text = (id: string) => host.querySelector(id)?.textContent;
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    await click('Build fixture');
    await click('Load history');
    expect(history).toHaveBeenLastCalledWith('initial-derived');
    expect(text('#current')).toBe('initial-derived');

    await click('Change settings');
    await click('Load history');
    expect(history).toHaveBeenLastCalledWith('second-root');
    expect(text('#historical')).toBe('initial-derived');
    expect(text('#current')).toBe('');

    await click('Build fixture');
    await click('Change settings again');
    await act(async () => { finish(built('stale-derived')); });
    expect(text('#historical')).toBe('stale-derived');
    expect(text('#current')).toBe('');
    await click('Load history');
    expect(history).toHaveBeenLastCalledWith('third-root');

    await click('Build fixture');
    await click('Import other book');
    await act(async () => { finish(built('old-book-derived')); });
    expect(text('#historical')).toBe('');
    expect(text('#current')).toBe('');
    expect(history.mock.calls.flat()).not.toContain('stale-derived');
    expect(history.mock.calls.flat()).not.toContain('old-book-derived');
  } finally {
    await act(async () => { root.unmount(); });
    build.mockRestore();
    history.mockRestore();
    pf.mockRestore();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

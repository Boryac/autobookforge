// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { CoverCanvas } from '../components/views/CoverForge';
import { PreflightCanvas } from '../components/views/Preflight';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst, BuildReportDto, PreflightReport } from '../types';

vi.mock('../ipc', async original => ({ ...await original<typeof import('../ipc')>(), isTauri: () => true }));
vi.mock('../components/fx', () => ({
  anchorOf: () => null, replayClass: () => {}, shootSightline: () => {},
  pulseStatusBar: () => {}, triggerCameraSweep: () => {},
}));

const baseline: BookAst = {
  title: 'Cover fixture', source_kind: 'txt', total_blocks: 1, word_count: 3,
  chapters: [{ id: 'one', title: 'Chapter one', word_count: 3, blocks: [{ kind: 'paragraph', text: 'Original' }] }],
};
const draft = { ...baseline, title: 'Draft with unsaved title' };
const pass: PreflightReport = { ready: true, checks: [], summary: { ok: 1, warns: 0, errors: 0 } };
const buildReceipt: BuildReportDto = {
  book_title: draft.title, chapters: 1, blocks: 1, epub: 'reviewed.epub',
  elapsed_ms: 4, changed_chapters: 1, cache_hit: false, artworks: [], cost_tier: 'L0', estimated_cost_micros: 0,
};

it('routes the cover mockup to native preflight without changing EPUB-only settings or exporting early', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  let finish!: (report: PreflightReport) => void;
  const preflight = vi.spyOn(api, 'preflight')
    .mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
    .mockResolvedValue(pass);
  const build = vi.spyOn(api, 'buildFromAst').mockResolvedValue(buildReceipt);
  function Harness() {
    const { ast, original, view, setView, setAst, loadAst, setOptions, setLang, options, dirty } = useStudio();
    useEffect(() => {
      setLang('en'); loadAst(baseline); setAst(draft); setView('cover');
      setOptions({ formats: ['epub'], out_dir: 'chosen-local-folder' });
    }, [loadAst, setAst, setView, setOptions, setLang]);
    return <>
      {view === 'preflight' ? <PreflightCanvas /> : <CoverCanvas />}
      <output id="cover-test-view">{view}</output>
      <output id="cover-test-formats">{options.formats.join(',')}</output>
      <output id="cover-test-draft">{ast?.title}</output>
      <output id="cover-test-original">{original?.title}</output>
      <output id="cover-test-dirty">{String(dirty)}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label);
  const text = (id: string) => host.querySelector('#' + id)?.textContent;
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    expect(text('cover-test-view')).toBe('cover');
    expect(host.textContent).toContain('This is a cover mockup, not a print proof.');
    expect(button('Export Print PDF')).toBeUndefined();
    expect(preflight).not.toHaveBeenCalled();
    await act(async () => button('Review export in Preflight')!.click());
    expect(text('cover-test-view')).toBe('preflight');
    expect(text('cover-test-formats')).toBe('epub');
    expect(text('cover-test-draft')).toBe(draft.title);
    expect(text('cover-test-original')).toBe(baseline.title);
    expect(text('cover-test-dirty')).toBe('true');
    expect(preflight).toHaveBeenCalledTimes(1);
    expect(preflight.mock.calls[0][1]).toMatchObject({ formats: ['epub'], out_dir: 'chosen-local-folder' });
    expect(button('Sign & Export Production Package')?.disabled).toBe(true);
    expect(build).not.toHaveBeenCalled();
    await act(async () => finish(pass));
    expect(button('Sign & Export Production Package')?.disabled).toBe(false);
    expect(build).not.toHaveBeenCalled();
    await act(async () => button('Sign & Export Production Package')!.click());
    expect(preflight).toHaveBeenCalledTimes(2);
    expect(build).toHaveBeenCalledTimes(1);
    expect(build.mock.calls[0][0].title).toBe(draft.title);
    expect(build.mock.calls[0][1]).toMatchObject({ formats: ['epub'], out_dir: 'chosen-local-folder' });
  } finally {
    await act(() => root.unmount());
    host.remove();
    preflight.mockRestore();
    build.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});


it('shows unset, exact entered, legacy and invalid ISBN only as metadata, and does not pass the mockup for a barcode', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const build = vi.spyOn(api, 'buildFromAst');
  const check = vi.spyOn(api, 'preflight');
  function Harness({ isbn }: { isbn?: string }) {
    const { loadAst, setLang } = useStudio();
    useEffect(() => { loadAst({ ...baseline, isbn }); setLang('en'); }, [loadAst, setLang, isbn]);
    return <CoverCanvas />;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const render = (isbn?: string) => act(async () => root.render(<StudioProvider><Harness isbn={isbn} /></StudioProvider>));
  try {
    for (const [entry, visible] of [
      [undefined, 'Not provided'],
      ['   ', 'Not provided'],
      [' 978-0-306-40615-7 ', '978-0-306-40615-7'],
      ['0-306-40615-2', '0-306-40615-2'],
      ['9780306406158', '9780306406158'],
      ['A'.repeat(63) + '😀' + 'truncated', 'A'.repeat(63) + '…'],
    ] as const) {
      await render(entry);
      expect(host.querySelector('#cover-isbn-metadata dt')?.textContent).toBe('ISBN from manuscript metadata');
      expect(host.querySelector('#cover-isbn-metadata dd bdi')?.textContent).toBe(visible);
      expect(host.textContent).toContain('No barcode is rendered in this mockup.');
      expect(host.querySelector('.jacket-back svg')).toBeNull();
      expect(host.querySelector('[aria-describedby="cover-mockup-scope"]')?.textContent).toContain('Review export in Preflight');
    }
    expect(check).not.toHaveBeenCalled();
    expect(build).not.toHaveBeenCalled();
  } finally {
    await act(() => root.unmount());
    host.remove();
    build.mockRestore();
    check.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

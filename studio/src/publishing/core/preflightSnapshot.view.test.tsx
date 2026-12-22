// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { StudioProvider, useStudio } from '../state/store';
import { PreflightCanvas } from '../components/views/Preflight';
import { OverviewCanvas } from '../components/views/Overview';
import type { AutoFixResult, BookAst, BuildOptions, PreflightReport } from '../types';

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: native.invoke }));
vi.mock('../filedrop', () => ({ useFileDrop: () => {} }));
vi.mock('../components/views/ExportHistory', () => ({ ExportHistory: () => null }));
vi.mock('../components/views/ReaderCompatibility', () => ({ ReaderCompatibility: () => null }));
vi.mock('../components/views/QualityDossierPanel', () => ({ QualityDossierPanel: () => null }));
vi.mock('../components/fx', () => ({
  anchorOf: () => null, replayClass: () => {}, shootSightline: () => {},
  pulseStatusBar: () => {}, triggerCameraSweep: () => {},
}));

const original: BookAst = { title: 'Original', author: 'Keep metadata', source_kind: 'txt', total_blocks: 1, word_count: 3,
  chapters: [{ id: 'sole', title: 'First', word_count: 3, blocks: [{ kind: 'paragraph', text: '中文,' }] }] };
const draft = (text: string, title = 'Original'): BookAst => ({
  ...original, title, chapters: [{ ...original.chapters[0], blocks: [{ ...original.chapters[0].blocks[0], text }] }],
});
const warning: PreflightReport = { ready: true, summary: { errors: 0, warns: 1, ok: 0 },
  checks: [{ id: 'fixture-warning', label: 'Current diagnostic', severity: 'warn', detail: 'Review fixture', fix: 'Local punctuation fix' }] };
const denied: PreflightReport = { ready: false, summary: { errors: 1, warns: 0, ok: 0 },
  checks: [{ id: 'fixture-denied', label: 'Blocked snapshot', severity: 'error', detail: 'Exact draft blocked' }] };
const readyBuild = { chapters: 1, elapsed_ms: 2, cache_hit: false, epub: 'fixture.epub' };
const gate = <T,>() => {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const pending = new Promise<T>((done, stop) => { resolve = done; reject = stop; });
  return { pending, resolve, reject };
};

function Harness() {
  const { ast, original: baseline, loadAst, setAst, setOptions, setView, view, pfReport } = useStudio();
  useEffect(() => { loadAst(original); setView('preflight'); }, [loadAst, setView]);
  return <>
    <button onClick={() => setAst(draft('我的新稿'))}>Test edit</button>
    <button onClick={() => loadAst(draft('导入原稿', 'Different book'))}>Test import</button>
    <button onClick={() => setOptions({ formats: ['web'], channel: 'kdp' })}>Test unsupported output</button>
    <button onClick={() => setOptions({ formats: ['epub'], channel: 'kdp' })}>Test EPUB-only output</button>
    <button onClick={() => setOptions({ formats: ['epub', 'pdf'], channel: 'kdp' })}>Test EPUB/PDF output</button>
    <button onClick={() => setOptions({ pdf_book_endnotes: true })}>Test PDF endnotes selected</button>
    <button onClick={() => setOptions({ out_dir: 'new-output' })}>Test output change</button>
    <button onClick={() => setOptions({ studio_sample: { mode: 'percent', amount: '' } })}>Test invalid sample</button>
    <button onClick={() => setOptions({ studio_sample: { mode: 'percent', amount: '50' } })}>Test ready sample</button>
    <button onClick={() => setView('overview')}>Test leave</button>
    <output id="draft-text">{ast?.chapters[0].blocks[0].text}</output>
    <output id="baseline-text">{baseline?.chapters[0].blocks[0].text}</output>
    <output id="metadata">{ast?.author}</output>
    <output id="active-preflight">{pfReport?.checks[0]?.label ?? 'pending'}</output>
    {view === 'overview' && <OverviewCanvas />}
    <PreflightCanvas />
  </>;
}

describe('Preflight workbench snapshot guard', () => {
  let element: HTMLDivElement;
  let root: ReturnType<typeof createRoot>;
  let checks: Array<Promise<PreflightReport>>;
  let fixes: Array<Promise<AutoFixResult>>;
  const button = (label: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.includes(label))!;
  const text = (selector: string) => element.querySelector(selector)?.textContent;
  const count = (command: string) => native.invoke.mock.calls.filter(([name]) => name === command).length;
  const click = async (name: string) => { await act(async () => button(name).click()); };
  const confirmRepair = async () => { await click('Review automatic repair'); await click('Apply low-risk repairs'); };

  beforeEach(async () => {
    (globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    localStorage.setItem('abf.lang', 'en');
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
    checks = []; fixes = [];
    native.invoke.mockReset().mockImplementation((cmd: string, _args: { ast: BookAst; options: BuildOptions }) => {
      if (cmd === 'preflight') return checks.shift() ?? Promise.resolve(warning);
      if (cmd === 'preflight_auto_fix') return fixes.shift() ?? Promise.reject(new Error('Unexpected fix'));
      if (cmd === 'build_from_ast') return Promise.resolve(_args.options.studio_sample?.amount === '50'
        ? { ...readyBuild, trial_copy_id: 37 } : readyBuild);
      if (cmd === 'copy_recent_trial_epub') return Promise.resolve({ path: 'C:\\Review\\trial.epub', bytes: 100,
        blake3: 'a'.repeat(64), publication_approved: false });
      return Promise.reject(new Error(`Unexpected IPC ${cmd}`));
    });
    element = document.createElement('div');
    document.body.append(element);
    root = createRoot(element);
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
  });

  afterEach(async () => {
    await act(() => root.unmount());
    element.remove();
    Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
    localStorage.removeItem('abf.lang');
    (globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = false;
  });

  it('does not let Overview send an unsupported Web format to the local desktop builder', async () => {
    await click('Test unsupported output');
    await click('Test leave');
    const callsBefore = count('preflight');
    await click('Forge Book (EPUB & PDF)');
    expect(count('build_from_ast')).toBe(0);
    expect(count('preflight')).toBe(callsBefore);
    expect(element.textContent).toContain('Choose EPUB, PDF, or both for local desktop export.');
  });

  it('states the real local channel scope and shows only the current native artifact receipt', async () => {
    await click('Test EPUB-only output');
    const scope = element.querySelector('[aria-label="Local export scope"]')!;
    expect(scope.textContent).toContain('Requested formats: EPUB');
    expect(scope.textContent).not.toContain('Requested formats: EPUB, PDF');
    expect(scope.textContent).toContain('kdp');
    expect(scope.textContent).toContain('does not sign or upload');
    expect(text('[aria-label="Current local export receipt"]')).toBeUndefined();
    await click('Check and export locally');
    const receipt = '[aria-label="Current local export receipt"]';
    expect(text(receipt)).toContain('fixture.epub');
    expect(text(receipt)).not.toContain('No output reported: PDF');

    await click('Test EPUB/PDF output');
    expect(text(receipt)).toBeUndefined();
    await click('Check and export locally');
    expect(text(receipt)).toContain('fixture.epub');
    expect(text(receipt)).toContain('No output reported: PDF');
    await click('Test edit');
    expect(text(receipt)).toBeUndefined();
    await click('Test PDF endnotes selected');
    expect(button('Check and export locally').disabled).toBe(true);
    expect(element.textContent).toContain('Preflight has not passed');
    expect(element.textContent).toContain('Book endnotes require local Typst on PATH.');
    expect(count('build_from_ast')).toBe(2);
  });

  it('uses a fresh checked snapshot from the actual Overview export button', async () => {
    await click('Test leave');
    const cta = 'Forge Book (EPUB & PDF)';
    const blocked = gate<PreflightReport>();
    checks.push(blocked.pending);
    await click(cta);
    expect(count('preflight')).toBe(2);
    expect(count('build_from_ast')).toBe(0);
    await act(async () => blocked.resolve(denied));
    expect(count('build_from_ast')).toBe(0);

    const stale = gate<PreflightReport>();
    checks.push(stale.pending);
    await click(cta);
    await click('Test output change');
    await act(async () => stale.resolve(warning));
    expect(count('build_from_ast')).toBe(0);

    await click(cta);
    const requests = native.invoke.mock.calls.filter(([cmd]) => cmd === 'preflight');
    const exactChecked = requests[requests.length - 1][1];
    const builds = native.invoke.mock.calls.filter(([cmd]) => cmd === 'build_from_ast');
    expect(builds).toHaveLength(1);
    expect(builds[0][1].ast).toBe(exactChecked.ast);
    expect(builds[0][1].options).toBe(exactChecked.options);
    expect(exactChecked.options.out_dir).toBe('new-output');
  });

  it('offers only the current native trial and sends one explicit local handoff after a destination', async () => {
    expect(button('Copy trial EPUB only')).toBeUndefined();
    await click('Test ready sample');
    expect(button('Copy trial EPUB only')).toBeUndefined();
    await click('Check and export locally');
    expect(button('Copy trial EPUB only')).toBeDefined();
    await click('Copy trial EPUB only');
    expect(count('copy_recent_trial_epub')).toBe(0);
    const save = button('Create the local copy');
    expect(save.disabled).toBe(true);
    await act(async () => {
      const input = element.querySelector<HTMLInputElement>('#trial-epub-destination')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, 'C:\\Review\\trial.epub');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(save.disabled).toBe(false);
    await click('Create the local copy');
    expect(native.invoke.mock.calls.filter(([name]) => name === 'copy_recent_trial_epub'))
      .toEqual([['copy_recent_trial_epub', { copyId: 37, destination: 'C:\\Review\\trial.epub' }]]);
    expect(element.textContent).toContain('Trial EPUB copied locally');
    await click('Test output change');
    expect(element.textContent).not.toContain('Trial EPUB copied locally');
    expect(button('Copy trial EPUB only')).toBeUndefined();
  });

  it('shows the native invalid-sample check and sends no checked export build', async () => {
    const diagnostic: PreflightReport = { ready: false, summary: { errors: 1, warns: 0, ok: 0 },
      checks: [{ id: 'sample.selection', label: 'Trial export scope', severity: 'error', detail: 'Invalid trial selection' }] };
    checks.push(Promise.resolve(diagnostic));
    await click('Test invalid sample');
    const result = gate<PreflightReport>();
    checks.push(result.pending);
    await click('Check and export locally');
    const calls = native.invoke.mock.calls.filter(([name]) => name === 'preflight');
    const request = calls[calls.length - 1][1].options;
    expect(request.studio_sample).toMatchObject({ mode: 'percent', amount: '' });
    await act(async () => result.resolve(diagnostic));
    expect(element.textContent).toContain('Invalid trial selection');
    expect(count('build_from_ast')).toBe(0);
  });

  it('offers one draft-wide action and sends no repair on review, Escape, or a stale confirmation', async () => {
    expect(element.querySelector('.diag-card button')).toBeNull();
    await click('Review automatic repair');
    const cancel = button('Cancel repair');
    expect(document.activeElement).toBe(cancel);
    expect(count('preflight_auto_fix')).toBe(0);
    await act(() => { cancel.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); });
    expect(button('Apply low-risk repairs')).toBeUndefined();
    expect(document.activeElement).toBe(button('Review automatic repair'));
    await click('Review automatic repair');
    await click('Test output change');
    expect(button('Apply low-risk repairs')).toBeUndefined();
    expect(count('preflight_auto_fix')).toBe(0);

    const accepted = gate<AutoFixResult>();
    fixes.push(accepted.pending);
    await confirmRepair();
    expect(count('preflight_auto_fix')).toBe(1);
    expect(count('build_from_ast')).toBe(0);
    await act(async () => accepted.resolve({ ast: original, skipped: 0, applied: 0, details: [], report: warning }));
    expect(text('#draft-text')).toBe(original.chapters[0].blocks[0].text);
    expect(text('#baseline-text')).toBe(original.chapters[0].blocks[0].text);
  });

  it('discards a late native autofix after import and rejects partial repair without changing the draft', async () => {
    const late = gate<AutoFixResult>();
    fixes.push(late.pending);
    await confirmRepair();
    expect(count('preflight_auto_fix')).toBe(1);
    await click('Test import');
    await act(async () => late.resolve({ ast: draft('中文，'), skipped: 0, applied: 1, details: [], report: warning }));
    expect(text('#draft-text')).toBe('导入原稿');
    expect(text('#baseline-text')).toBe('导入原稿');
    const staleOptions = gate<AutoFixResult>();
    fixes.push(staleOptions.pending);
    await confirmRepair();
    await click('Test output change');
    await act(async () => staleOptions.resolve({ ast: draft('过期选项的修复'), skipped: 0, applied: 1, details: [], report: warning }));
    expect(text('#draft-text')).toBe('导入原稿');
    const partial = gate<AutoFixResult>();
    fixes.push(partial.pending);
    await confirmRepair();
    await act(async () => partial.resolve({ ast: draft('半份修复'), skipped: 1, applied: 1, details: [], report: warning }));
    expect(text('#draft-text')).toBe('导入原稿');
    const current = gate<AutoFixResult>();
    fixes.push(current.pending);
    await confirmRepair();
    await act(async () => current.resolve({ ast: { ...draft('本次修复。'), author: 'Do not replace metadata' }, skipped: 0, applied: 1, details: [], report: warning }));
    expect(text('#draft-text')).toBe('本次修复。');
    expect(text('#metadata')).toBe('Keep metadata');
    expect(text('#baseline-text')).toBe('导入原稿');
    expect(count('build_from_ast')).toBe(0);
  });

  it('rejects stale checks or leave, and builds only once for the exact freshly checked snapshot', async () => {
    const staleBackground = gate<PreflightReport>();
    checks.push(staleBackground.pending);
    await click('Test edit');
    const newerReady = gate<PreflightReport>();
    checks.push(newerReady.pending);
    await click('Test import');
    await act(async () => newerReady.resolve(warning));
    await act(async () => staleBackground.resolve(denied));
    expect(text('#active-preflight')).toBe('Current diagnostic');

    const checking = gate<PreflightReport>();
    checks.push(checking.pending);
    await click('Check and export locally');
    expect(count('build_from_ast')).toBe(0);
    await click('Test output change');
    await act(async () => checking.resolve(warning));
    expect(count('build_from_ast')).toBe(0);

    const blocked = gate<PreflightReport>();
    checks.push(blocked.pending);
    await click('Check and export locally');
    await act(async () => blocked.resolve(denied));
    expect(count('build_from_ast')).toBe(0);

    await click('Test output change');
    const cancelled = gate<PreflightReport>();
    checks.push(cancelled.pending);
    await click('Check and export locally');
    await act(async () => cancelled.reject(new Error('Native check cancelled')));
    expect(count('build_from_ast')).toBe(0);

    const left = gate<PreflightReport>();
    checks.push(left.pending);
    await click('Check and export locally');
    await click('Test leave');
    await act(async () => left.resolve(warning));
    expect(count('build_from_ast')).toBe(0);

    await click('Test output change');
    const exact = gate<PreflightReport>();
    checks.push(exact.pending);
    await act(async () => {
      const clickTarget = button('Check and export locally');
      clickTarget.click();
      clickTarget.click();
    });
    const preflights = native.invoke.mock.calls.filter(([name]) => name === 'preflight');
    const [,checked] = preflights[preflights.length - 1];
    await act(async () => exact.resolve(warning));
    const nativeBuilds = native.invoke.mock.calls.filter(([name]) => name === 'build_from_ast');
    expect(nativeBuilds).toHaveLength(1);
    expect(nativeBuilds[0][1].ast).toBe(checked.ast);
    expect(nativeBuilds[0][1].options).toBe(checked.options);
    expect(nativeBuilds[0][1].options.out_dir).toBe('new-output');
  });
});

// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ProofreadCanvas, ProofreadContext } from '../components/views/Proofread';
import { PreflightCanvas } from '../components/views/Preflight';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { mockApplyPatches } from './editing';
import type { ApplyPatchesResult, BookAst, ProofPatchDto } from '../types';

const ast: BookAst = { title: 'Proof fixture', source_kind: 'txt', word_count: 9, total_blocks: 1,
  chapters: [{ id: 'stable', title: 'One', word_count: 9, blocks: [{ kind: 'paragraph', text: 'word word' }] }] };
const good: ProofPatchDto = { id: 1, chapter_index: 0, block_index: 0, block_start: 5, original: 'word',
  replacement: 'fixed', kind: 'review', level: 'L1', reason: 'Test proof', confidence: 1, actionable: true };
const bad = { ...good, id: 2, block_start: 2 };

it('never approves skipped or stale results, and approves an exact change only on the active draft', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  let patches = [good, bad];
  const scan = vi.spyOn(api, 'proofreadText').mockImplementation(async () => ({
    patches, total: patches.length, scanned_bytes: 9, protected_bytes: 0,
  }));
  const apply = vi.spyOn(api, 'applyProofPatches').mockImplementation(async (source, batch) => mockApplyPatches(source, batch));
  function Harness() {
    const { ast: current, original, proof, loadAst, setAst, runProofread, acceptL12, setProofSelectedId, toasts, setLang } = useStudio();
    useEffect(() => { loadAst(ast); setLang('en'); }, [loadAst, setLang]);
    return <>
      <ProofreadCanvas />
      <button onClick={() => void runProofread()}>Scan fixture</button>
      <button onClick={() => void acceptL12()}>Batch fixture</button>
      <button onClick={() => setProofSelectedId(2)}>Choose broken patch</button>
      <button onClick={() => current && setAst({ ...current, title: 'Live unsaved edit' })}>Edit during IPC</button>
      <button onClick={() => current && setAst({ ...current, chapters: [{ ...current.chapters[0], blocks: [
        { kind: 'paragraph', text: 'word word changed' },
      ] }] })}>Change body after scan</button>
      <button onClick={() => current && setAst({ ...current, chapters: ast.chapters })}>Restore body</button>
      <output id="proof-draft">{current?.title}: {current?.chapters[0].blocks[0].text}</output>
      <output id="proof-source">{original?.chapters[0].blocks[0].text}</output>
      <output id="proof-status">{proof.map(item => item.status).join(',')}</output>
      <output id="proof-toasts">{toasts.map(toast => toast.msg).join(' ')}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const read = (selector: string) => host.querySelector(selector)?.textContent;
  const click = async (label: string) => {
    const button = [...host.querySelectorAll('button')].find(node => node.textContent?.trim().startsWith(label));
    expect(button).toBeTruthy();
    await act(async () => { button!.click(); });
  };
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await click('Scan fixture');
    const keyboard = (target: Element, key: string, options: KeyboardEventInit = {}) => act(async () => {
      (target as HTMLElement).focus();
      target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...options }));
    });
    const outside = [...host.querySelectorAll('button')].find(node => node.textContent === 'Edit during IPC')!;
    await keyboard(outside, 'r');
    expect(read('#proof-status')).toBe('Proposed,Proposed');
    expect(apply).not.toHaveBeenCalled();

    const region = host.querySelector('#diff-split')!;
    await keyboard(region, 'a', { isComposing: true });
    await keyboard(region, 'a', { repeat: true });
    await keyboard(region, 'a', { ctrlKey: true });
    expect(read('#proof-status')).toBe('Proposed,Proposed');
    expect(apply).not.toHaveBeenCalled();
    await keyboard(region, 'r');
    expect(read('#proof-status')).toBe('Rejected,Proposed');
    expect(apply).not.toHaveBeenCalled();

    await click('Scan fixture');
    await click('Batch fixture');
    expect(apply).toHaveBeenCalledTimes(1);
    expect(read('#proof-status')).toBe('Proposed,Proposed');
    expect(read('#proof-draft')).toBe('Proof fixture: word word');
    await click('Choose broken patch');
    const approve = () => [...host.querySelectorAll('button')].find(node => node.textContent?.trim().startsWith('Approve'))!;
    expect(approve().disabled).toBe(true);
    expect(read('#proof-anchor-hold')).toContain('exact source location');
    expect(host.querySelector('#diff-split .hl-del, #diff-split .hl-add')).toBeNull();
    await keyboard(host.querySelector('#diff-split')!, 'a');
    expect(apply).toHaveBeenCalledTimes(1);
    expect(read('#proof-status')).toBe('Proposed,Proposed');
    expect(host.querySelector('#diff-stamp')?.hasAttribute('hidden')).toBe(true);
    await keyboard(host.querySelector('#diff-split')!, 'r');
    expect(read('#proof-status')).toBe('Proposed,Rejected');

    patches = [good];
    await click('Scan fixture');
    const added = host.querySelector('#diff-split .hl-add')!;
    expect(added.previousSibling?.textContent).toBe('word ');
    expect(added.textContent).toBe('fixed');
    await click('Change body after scan');
    expect(approve().disabled).toBe(true);
    expect(read('#proof-anchor-hold')).toContain('exact source location');
    expect(host.querySelector('#diff-split .hl-add')).toBeNull();
    await keyboard(host.querySelector('#diff-split')!, 'a');
    expect(apply).toHaveBeenCalledTimes(1);
    await click('Restore body');
    await click('Scan fixture');
    let release!: (result: ApplyPatchesResult) => void;
    apply.mockImplementationOnce(() => new Promise(resolve => { release = resolve; }));
    await click('Approve');
    const [source, request] = apply.mock.lastCall!;
    await click('Edit during IPC');
    await act(async () => { release(mockApplyPatches(source, request)); });
    expect(read('#proof-draft')).toBe('Live unsaved edit: word word');
    expect(read('#proof-status')).toBe('Proposed');

    await click('Scan fixture');
    const beforeExact = apply.mock.calls.length;
    await keyboard(host.querySelector('#diff-split')!, 'a');
    expect(apply).toHaveBeenCalledTimes(beforeExact + 1);
    expect(read('#proof-draft')).toBe('Live unsaved edit: word fixed');
    expect(read('#proof-source')).toBe('word word');
    expect(read('#proof-status')).toBe('Approved');
  } finally {
    await act(() => root.unmount());
    scope.IS_REACT_ACT_ENVIRONMENT = false;
    host.remove();
    scan.mockRestore();
    apply.mockRestore();
  }
});

it('holds conflicting or empty batch anchors in both controls and applies adjacent exact L1/L2 edits together', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const shared = { ...good, block_start: 0, replacement: 'word-prefix' };
  const overlap: ProofPatchDto = { ...shared, id: 2, replacement: 'word-ending', level: 'L2' };
  const left = { ...shared, original: 'word ', replacement: 'left ' };
  const right: ProofPatchDto = { ...good, id: 2, level: 'L2', replacement: 'right' };
  const ignored: ProofPatchDto = { ...left, id: 3, level: 'L3', replacement: 'ignored ' };
  let patches = [overlap, shared, ignored];
  const scan = vi.spyOn(api, 'proofreadText').mockImplementation(async () => ({
    patches, total: patches.length, scanned_bytes: 9, protected_bytes: 0,
  }));
  const apply = vi.spyOn(api, 'applyProofPatches').mockImplementation(async (source, batch) => mockApplyPatches(source, batch));
  function Harness() {
    const { ast: current, original, proof, loadAst, setAst, runProofread, setLang } = useStudio();
    useEffect(() => { loadAst(ast); setLang('en'); }, [loadAst, setLang]);
    return <><ProofreadContext /><ProofreadCanvas />
      <button onClick={() => void runProofread()}>Scan batches</button>
      <button onClick={() => current && setAst({ ...current, chapters: [{ ...ast.chapters[0],
        blocks: [{ kind: 'paragraph', text: 'changed word' }],
      }] })}>Invalidate conflicts</button>
      <button onClick={() => current && setAst({ ...current, chapters: ast.chapters })}>Restore fixture</button>
      <output id="batch-draft">{current?.chapters[0].blocks[0].text}</output>
      <output id="batch-original">{original?.chapters[0].blocks[0].text}</output>
      <output id="batch-status">{proof.map(item => item.status).join(',')}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const buttons = () => [...host.querySelectorAll('button')].filter(node => node.textContent?.startsWith('Accept all pending'));
  const rescan = () => act(async () => { [...host.querySelectorAll('button')].find(node => node.textContent === 'Scan batches')!.click(); });
  const clickBatch = (i: number) => act(async () => { buttons()[i].click(); });
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await rescan();
    expect(buttons()).toHaveLength(2);
    expect(buttons().every(button => button.disabled)).toBe(true);
    expect(host.textContent).toContain('overlap');
    await clickBatch(0);
    await clickBatch(1);
    expect(apply).not.toHaveBeenCalled();
    expect(host.querySelector('#batch-draft')?.textContent).toBe('word word');
    const conflict = () => host.querySelector('[aria-label="Overlapping suggestions"]');
    const options = () => [...(conflict()?.querySelectorAll('button') ?? [])];
    const clickControl = (label: string) => act(async () => {
      [...host.querySelectorAll('button')].find(node => node.textContent?.trim().startsWith(label))!.click();
    });
    expect(conflict()).not.toBeNull();
    expect(conflict()?.textContent).toContain('Block 1');
    expect(options()).toHaveLength(2);
    expect(options().every(button => button.textContent?.includes('[0, 4)'))).toBe(true);
    await act(() => options()[0].click());
    expect(host.querySelector('#diff-split .hl-add')?.textContent).toBe('word-prefix');
    await act(() => options()[1].click());
    expect(host.querySelector('#diff-split .hl-add')?.textContent).toBe('word-ending');
    expect(host.querySelector('#batch-status')?.textContent).toBe('Proposed,Proposed,Proposed');
    expect(apply).not.toHaveBeenCalled();
    await clickControl('Reject');
    expect(host.querySelector('#batch-status')?.textContent).toBe('Rejected,Proposed,Proposed');
    expect(conflict()).toBeNull();
    expect(buttons().every(button => !button.disabled)).toBe(true);
    expect(apply).not.toHaveBeenCalled();
    expect(host.querySelector('#batch-original')?.textContent).toBe('word word');

    await rescan();
    expect(options()).toHaveLength(2);
    await clickControl('Invalidate conflicts');
    expect(conflict()).toBeNull();
    expect(buttons().every(button => button.disabled)).toBe(true);
    await clickControl('Restore fixture');
    // Hide queue rows to exercise duplicate proof IDs only in the separate conflict navigation.
    const status = host.querySelector<HTMLOptionElement>('select option[value="Approved"]')!.closest('select')!;
    await act(() => { status.value = 'Approved'; status.dispatchEvent(new Event('change', { bubbles: true })); });
    patches = [{ ...overlap, id: shared.id }, shared, ignored];
    await rescan();
    expect(options()).toHaveLength(0);
    expect(conflict()?.textContent).toContain('rescan');
    expect(apply).not.toHaveBeenCalled();

    patches = [{ ...left, original: '' }, right];
    await rescan();
    expect(buttons().every(button => button.disabled)).toBe(true);
    expect(host.textContent).toContain('source location');
    await clickBatch(0);
    expect(apply).not.toHaveBeenCalled();

    patches = [right, ignored, left];
    await rescan();
    expect(buttons().every(button => !button.disabled)).toBe(true);
    await clickBatch(1);
    expect(apply).toHaveBeenCalledOnce();
    expect(apply.mock.lastCall?.[1]).toHaveLength(2);
    expect(host.querySelector('#batch-status')?.textContent).toBe('Approved,Proposed,Approved');
    expect(host.querySelector('#batch-draft')?.textContent).toBe('left right');
    expect(host.querySelector('#batch-original')?.textContent).toBe('word word');
  } finally {
    await act(() => root.unmount());
    scope.IS_REACT_ACT_ENVIRONMENT = false;
    host.remove();
    scan.mockRestore();
    apply.mockRestore();
  }
});


it('holds export while the explicitly approved proof patch is in flight and exports only after retry on the corrected draft', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  let release!: (result: ApplyPatchesResult) => void;
  const scan = vi.spyOn(api, 'proofreadText').mockResolvedValue({ patches: [good], total: 1, scanned_bytes: 9, protected_bytes: 0 });
  const apply = vi.spyOn(api, 'applyProofPatches').mockImplementation(() => new Promise(resolve => { release = resolve; }));
  const preflight = vi.spyOn(api, 'preflight').mockResolvedValue({ ready: true, checks: [], summary: { ok: 0, errors: 0, warns: 0 } });
  const build = vi.spyOn(api, 'buildFromAst').mockResolvedValue({
    book_title: ast.title, chapters: 1, blocks: 1, changed_chapters: 1, cache_hit: false, artworks: [],
    cost_tier: 'L0', estimated_cost_micros: 0, elapsed_ms: 2, epub: 'fixture.epub',
  });
  function Harness() {
    const { loadAst, setLang, setOptions, view, setView, runProofread, ast: active, original, proof, toasts } = useStudio();
    useEffect(() => { loadAst(ast); setLang('en'); setOptions({ formats: ['epub'] }); setView('proofread'); }, [loadAst, setLang, setOptions, setView]);
    return <>
      {view === 'proofread' ? <ProofreadCanvas /> : <PreflightCanvas />}
      <button onClick={() => void runProofread()}>Scan export fixture</button>
      <button onClick={() => setView('preflight')}>Go to export preflight</button>
      <output id="export-proof-draft">{active?.chapters[0].blocks[0].text}</output>
      <output id="export-proof-original">{original?.chapters[0].blocks[0].text}</output>
      <output id="export-proof-status">{proof.map(item => item.status).join(',')}</output>
      <output id="export-proof-toast">{toasts.map(item => item.msg).join(' ')}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const click = (label: string) => act(async () => {
    const button = [...host.querySelectorAll('button')].find(node => node.textContent?.trim().startsWith(label));
    expect(button).toBeDefined();
    button!.click();
  });
  const value = (selector: string) => host.querySelector(selector)?.textContent;
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    await click('Scan export fixture');
    await click('Approve');
    const [source, request] = apply.mock.calls[0];
    await click('Go to export preflight');
    const checks = preflight.mock.calls.length;
    await click('Check and export locally');
    expect(build).not.toHaveBeenCalled();
    expect(preflight.mock.calls).toHaveLength(checks);
    expect(value('#export-proof-toast')).toContain('Wait for the approved proofreading change');
    expect(value('#export-proof-draft')).toBe('word word');

    await act(async () => release(mockApplyPatches(source, request)));
    expect(value('#export-proof-draft')).toBe('word fixed');
    expect(value('#export-proof-original')).toBe('word word');
    expect(value('#export-proof-status')).toBe('Approved');
    expect(build).not.toHaveBeenCalled();
    await click('Check and export locally');
    expect(build).toHaveBeenCalledTimes(1);
    const checked = preflight.mock.calls[preflight.mock.calls.length - 1][0];
    expect(checked.chapters[0].blocks[0].text).toBe('word fixed');
    expect(build.mock.calls[0][0]).toBe(checked);
  } finally {
    await act(async () => root.unmount());
    Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
    host.remove();
    scan.mockRestore(); apply.mockRestore(); preflight.mockRestore(); build.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

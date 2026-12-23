// @vitest-environment jsdom
import { act, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { expect, it, vi } from 'vitest';
import { ImportWizard } from '../components/views/ImportWizard';
import { StudioProvider, useStudio } from '../state/store';
import { previewImportNoteReview, type AtxNoteReview } from './importNoteReview';
import type { BookAst } from '../types';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

const manuscript: BookAst = { title: 'ATX note fixture', source_kind: 'markdown',
  total_blocks: 2, word_count: 8, chapters: [
    { id: 'a', title: 'First', blocks: [{ kind: 'paragraph', text: 'Ordinary text.' }], word_count: 2 },
    { id: 'b', title: 'Second', blocks: [{ kind: 'paragraph', text: '\u4e2d\u6587\u{1f642} [^9] literal' }], word_count: 6 },
  ] };
const note_review: AtxNoteReview = { chapter_count: 2, chapters: [
  { source_chapter_index: 0, markers: [], diagnostics: { unresolved_reference_count: 0, unresolved_locations: [],
    ids_truncated: false, coverage_limited: false, locations_truncated: false } },
  { source_chapter_index: 1, markers: ['[^9]'], diagnostics: { unresolved_reference_count: 1,
    unresolved_locations: [{ block_index: 0, note_id: 9, normalized_block_utf8: { start: 11, end: 15 } }],
    ids_truncated: false, coverage_limited: false, locations_truncated: false } },
] };

function Harness() {
  const { ast } = useStudio();
  return <><ImportWizard /><output id="active-book">{ast?.title ?? ''}</output><output id="active-blocks">{JSON.stringify(ast?.chapters ?? [])}</output></>;
}

it('uses one existing import IPC for an explicit note review and locates only the exact original position', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  const call = vi.mocked(invoke);
  call.mockResolvedValue({ manuscript, note_review });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => {
      const field = host.querySelector<HTMLInputElement>('form input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, 'C:/fixtures/notes.md');
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(host.querySelector('#import-atx-note-review')).toBeNull();
    await act(() => host.querySelector<HTMLInputElement>('#import-atx-headings')!.click());
    expect(host.querySelector<HTMLInputElement>('#import-atx-note-review')?.checked).toBe(false);
    await act(() => host.querySelector<HTMLInputElement>('#import-atx-note-review')!.click());
    await act(async () => { host.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    const calls = call.mock.calls.filter(([cmd]) => cmd === 'ingest_book');
    expect(calls).toEqual([['ingest_book', { path: 'C:/fixtures/notes.md', headingPolicy: 'markdown_atx_hierarchy', includeNoteReview: true }]]);
    expect(host.querySelector('#active-book')?.textContent).toBe('');
    const locator = host.querySelector<HTMLButtonElement>('button[aria-controls="import-chapter-preview"]')!;
    await act(() => locator.click());
    const picker = host.querySelector<HTMLSelectElement>('#import-preview-chapter')!;
    expect(picker.value).toBe('1');
    expect(document.activeElement).toBe(picker);
    const proof = host.querySelector('#import-chapter-preview [role=status]')!;
    expect(proof.textContent).toContain('[11, 15)');
    expect(proof.querySelector('code')?.textContent).toBe('[^9]');
    expect(manuscript.chapters[1].blocks[0].text).toContain('[^9]');
    expect(host.querySelector('#active-book')?.textContent).toBe('');
    expect(call.mock.calls.some(([name]) => name === 'save_studio_draft')).toBe(false);
  } finally {
    await act(() => root.unmount());
    Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
    call.mockReset();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('distinguishes wrong scope, incomplete coverage, and mismatched token locators', () => {
  expect(previewImportNoteReview(manuscript, null)).toBeNull();
  expect(previewImportNoteReview(manuscript, { ...note_review, chapter_count: 1 })).toBeNull();
  const limited = previewImportNoteReview(manuscript, { ...note_review, chapters: [note_review.chapters[0]] });
  expect(limited).toMatchObject({ unresolved: 0, partial: true, checkedChapters: 1 });
  const mismatched = previewImportNoteReview(manuscript, { ...note_review, chapters: [
    note_review.chapters[0], { ...note_review.chapters[1], markers: ['[^7]'] },
  ] });
  expect(mismatched).toMatchObject({ unresolved: 1, locators: [] });
  const valid = previewImportNoteReview(manuscript, note_review);
  expect(valid?.locators).toMatchObject([{ sourceChapterIndex: 1, blockIndex: 0, literal: '[^9]', byteStart: 11, byteEnd: 15 }]);
});

it.each([false, true])('stages one selected same-chapter target, rechecks on Confirm, and rejects unexpected output: %s', async wrongText => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  const book: BookAst = { ...manuscript, total_blocks: 3, chapters: [
    manuscript.chapters[0], { ...manuscript.chapters[1], blocks: [...manuscript.chapters[1].blocks,
      { kind: 'paragraph', text: '[^4]: Existing local note.' }] },
  ] };
  const snapshot = JSON.stringify(book);
  const review = { ...note_review, relink_generation: 31, chapters: [
    note_review.chapters[0], { ...note_review.chapters[1], relink_target_ids: [4] },
  ] };
  const preview = {
    preview_id: 17, source_chapter_index: 1, chapter_id: 'b', block_index: 0,
    normalized_block_utf8: { start: 11, end: 15 }, old_marker: '[^9]', replacement_marker: '[^4]',
    target_note_id: 4, block_after_blake3: 'a'.repeat(64),
  };
  const call = vi.mocked(invoke);
  call.mockImplementation(async command => {
    if (command === 'ingest_book') return { manuscript: book, note_review: review };
    if (command === 'preview_import_note_relink') return preview;
    if (command === 'confirm_import_note_relink') return {
      preview, after_text: wrongText ? '\u4e2d\u6587\u{1f642} [^4] Unexpected' : '\u4e2d\u6587\u{1f642} [^4] literal',
    };
    return null;
  });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => {
      const field = host.querySelector<HTMLInputElement>('form input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, 'C:/fixtures/notes.md');
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(() => host.querySelector<HTMLInputElement>('#import-atx-headings')!.click());
    await act(() => host.querySelector<HTMLInputElement>('#import-atx-note-review')!.click());
    await act(async () => { host.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    await act(() => host.querySelector<HTMLButtonElement>('button[aria-controls="import-chapter-preview"]')!.click());
    const target = host.querySelector<HTMLSelectElement>('#import-note-target')!;
    expect([...target.options].map(option => option.value)).toEqual(['', '4']);
    expect(host.querySelector<HTMLButtonElement>('#import-note-stage')?.disabled).toBe(true);
    await act(() => { target.value = '4'; target.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(async () => { host.querySelector<HTMLButtonElement>('#import-note-stage')!.click(); });
    expect(call.mock.calls.filter(([cmd]) => cmd === 'preview_import_note_relink')).toEqual([[
      'preview_import_note_relink', { generation: 31, current: book.chapters[1],
        choice: { source_chapter_index: 1, block_index: 0, normalized_block_utf8: { start: 11, end: 15 },
          expected_marker: '[^9]', unresolved_note_id: 9, target_note_id: 4 } },
    ]]);
    expect(host.textContent).toContain('[^9] → [^4]');
    expect(host.querySelector('#active-book')?.textContent).toBe('');
    expect(JSON.stringify(book)).toBe(snapshot);
    expect(call.mock.calls.some(([cmd]) => cmd === 'confirm_import_note_relink')).toBe(false);

    await act(async () => host.querySelector<HTMLButtonElement>('button.btn-vermilion')!.click());
    expect(call.mock.calls.filter(([cmd]) => cmd === 'confirm_import_note_relink')).toEqual([[
      'confirm_import_note_relink', { generation: 31, previewId: 17, current: book.chapters[1] },
    ]]);
    expect(call.mock.calls.filter(([cmd]) => cmd === 'ingest_book')).toHaveLength(1);
    expect(call.mock.calls.some(([cmd]) => cmd === 'save_studio_draft')).toBe(false);
    expect(JSON.stringify(book)).toBe(snapshot);
    if (wrongText) {
      expect(host.querySelector('#active-book')?.textContent).toBe('');
      expect(host.querySelector('[role=alert]')).not.toBeNull();
    } else {
      expect(host.querySelector('#active-book')?.textContent).toBe(book.title);
      const chapters = JSON.parse(host.querySelector('#active-blocks')!.textContent!);
      expect(chapters[1].blocks[0].text).toBe('\u4e2d\u6587\u{1f642} [^4] literal');
      expect(chapters[1].blocks[1]).toEqual(book.chapters[1].blocks[1]);
      expect(chapters[0]).toEqual(book.chapters[0]);
    }
  } finally {
    await act(() => root.unmount());
    Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
    call.mockReset();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});


it.each(['different draft', 'unmounted'] as const)('cannot load a delayed confirmation after %s', async change => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const priorAct = scope.IS_REACT_ACT_ENVIRONMENT;
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const previousRuntime = Object.getOwnPropertyDescriptor(window, '__TAURI_INTERNALS__');
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  const book: BookAst = { ...manuscript, total_blocks: 3, chapters: [
    manuscript.chapters[0], { ...manuscript.chapters[1], blocks: [...manuscript.chapters[1].blocks,
      { kind: 'paragraph', text: '[^4]: Existing local note.' }] },
  ] };
  const initial = { ...manuscript, title: 'Old active manuscript' };
  const latest = { ...manuscript, title: 'Newly loaded manuscript' };
  const manual = { ...latest, title: 'New actively edited draft', chapters: [
    { ...latest.chapters[0], blocks: [{ kind: 'paragraph' as const, text: 'New work must stay.' }] },
    latest.chapters[1],
  ] };
  const sourceBefore = JSON.stringify(book);
  const review = { ...note_review, relink_generation: 31, chapters: [
    note_review.chapters[0], { ...note_review.chapters[1], relink_target_ids: [4] },
  ] };
  const preview = {
    preview_id: 17, source_chapter_index: 1, chapter_id: 'b', block_index: 0,
    normalized_block_utf8: { start: 11, end: 15 }, old_marker: '[^9]', replacement_marker: '[^4]',
    target_note_id: 4, block_after_blake3: 'a'.repeat(64),
  };
  const receipt = { preview, after_text: book.chapters[1].blocks[0].text.replace('[^9]', '[^4]') };
  let finish!: (value: typeof receipt) => void;
  const call = vi.mocked(invoke);
  call.mockImplementation(async command => {
    if (command === 'ingest_book') return { manuscript: book, note_review: review };
    if (command === 'preview_import_note_relink') return preview;
    if (command === 'confirm_import_note_relink') return new Promise<typeof receipt>(resolve => { finish = resolve; });
    return null;
  });
  function LiveHarness() {
    const { ast, setAst, loadAst, setLang, dirty } = useStudio();
    const [show, setShow] = useState(true);
    useEffect(() => { setLang('en'); loadAst(initial); }, [setLang, loadAst]);
    return <>
      {show && <ImportWizard />}
      <button id="edit-active" onClick={() => { loadAst(latest); setAst(manual); }}>Open and edit another manuscript</button>
      <button id="leave-import" onClick={() => setShow(false)}>Leave import review</button>
      <output id="retained-title">{ast?.title ?? ''}</output>
      <output id="retained-text">{ast?.chapters[0]?.blocks[0]?.text ?? ''}</output>
      <output id="retained-dirty">{String(dirty)}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(item => item.textContent?.trim() === label);
  try {
    await act(() => root.render(<StudioProvider><LiveHarness /></StudioProvider>));
    await act(() => {
      const field = host.querySelector<HTMLInputElement>('form input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, 'C:/fixtures/notes.md');
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(() => host.querySelector<HTMLInputElement>('#import-atx-headings')!.click());
    await act(() => host.querySelector<HTMLInputElement>('#import-atx-note-review')!.click());
    await act(async () => { host.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    await act(() => host.querySelector<HTMLButtonElement>('button[aria-controls="import-chapter-preview"]')!.click());
    await act(() => {
      const pick = host.querySelector<HTMLSelectElement>('#import-note-target')!;
      pick.value = '4'; pick.dispatchEvent(new Event('change', { bubbles: true }));
    });
    await act(async () => host.querySelector<HTMLButtonElement>('#import-note-stage')!.click());
    expect(host.textContent).toContain('Only this occurrence will change');
    await act(async () => button('Confirm and open in Studio')!.click());
    expect(call.mock.calls.filter(([cmd]) => cmd === 'confirm_import_note_relink')).toHaveLength(1);
    expect(typeof finish).toBe('function');
    const reviewTitle = [...host.querySelectorAll('label')].find(label => label.textContent === 'Title')!.querySelector('input')!;
    expect(reviewTitle.disabled).toBe(true);
    if (change === 'different draft') {
      // Advance the live store and resolve native in one React batch.
      await act(async () => {
        host.querySelector<HTMLButtonElement>('#edit-active')!.click();
        finish(receipt);
      });
      expect(host.querySelector('#retained-title')?.textContent).toBe('New actively edited draft');
      expect(host.querySelector('#retained-text')?.textContent).toBe('New work must stay.');
      expect(host.querySelector('#retained-dirty')?.textContent).toBe('true');
      expect(host.querySelector('[role="alert"]')?.textContent).toContain('No draft was opened');
      expect(button('Confirm and open in Studio')?.disabled).toBe(true);
      expect(button('Choose another manuscript')?.disabled).toBe(false);
    } else {
      await act(() => host.querySelector<HTMLButtonElement>('#leave-import')!.click());
      await act(async () => finish(receipt));
      expect(host.querySelector('#import-wizard-title')).toBeNull();
      expect(host.querySelector('#retained-title')?.textContent).toBe('Old active manuscript');
    }
    expect(call.mock.calls.filter(([cmd]) => cmd === 'confirm_import_note_relink')).toHaveLength(1);
    expect(call.mock.calls.some(([cmd]) => cmd === 'save_studio_draft')).toBe(false);
    expect(JSON.stringify(book)).toBe(sourceBefore);
  } finally {
    await act(() => root.unmount());
    if (previousRuntime) Object.defineProperty(window, '__TAURI_INTERNALS__', previousRuntime);
    else Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
    call.mockReset();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = priorAct;
  }
});


it('shows only exact native duplicate definition positions as read-only evidence, independently of unresolved links', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  const duplicates = { ...manuscript, total_blocks: 4, chapters: [
    { ...manuscript.chapters[0], blocks: [...manuscript.chapters[0].blocks,
      { kind: 'paragraph' as const, text: '[^01]  First body' }, { kind: 'paragraph' as const, text: '[^1]: Repeated body' }] },
    manuscript.chapters[1],
  ] };
  const locations = [{ first_block_index: 1, block_index: 2, note_id: 1, normalized_block_utf8: { start: 0, end: 4 } }];
  const valid: AtxNoteReview = { ...note_review, chapters: note_review.chapters.map((row, index) => ({
    ...row, diagnostics: { ...row.diagnostics, duplicate_explicit_definition_count: index === 0 ? 1 : 0,
      duplicate_explicit_definition_locations: index === 0 ? locations : [], duplicate_definition_locations_truncated: false },
  })) };
  const malformed = { ...valid, chapters: [
    { ...valid.chapters[0], diagnostics: { ...valid.chapters[0].diagnostics,
      duplicate_explicit_definition_locations: [{ ...locations[0], first_block_index: 0 }] } },
    valid.chapters[1],
  ] };
  const falseZero = { ...valid, chapters: [
    { ...valid.chapters[0], diagnostics: { ...valid.chapters[0].diagnostics,
      duplicate_explicit_definition_count: 0, duplicate_explicit_definition_locations: [] } },
    valid.chapters[1],
  ] };
  expect(previewImportNoteReview(duplicates, valid)?.duplicates).toMatchObject({ state: 'ready', count: 1, partial: false });
  expect(previewImportNoteReview(duplicates, note_review)?.duplicates).toEqual({ state: 'legacy' });
  expect(previewImportNoteReview(duplicates, falseZero)?.duplicates).toEqual({ state: 'held' });
  expect(previewImportNoteReview(duplicates, malformed)).toMatchObject({ unresolved: 1, duplicates: { state: 'held' } });
  const call = vi.mocked(invoke);
  call.mockResolvedValue({ manuscript: duplicates, note_review: valid });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => {
      const field = host.querySelector<HTMLInputElement>('form input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, 'C:/fixtures/repeated.md');
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(() => host.querySelector<HTMLInputElement>('#import-atx-headings')!.click());
    await act(() => host.querySelector<HTMLInputElement>('#import-atx-note-review')!.click());
    await act(async () => { host.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    const row = host.querySelector('section[aria-label="Repeated note definitions"], section[aria-label="\u91cd\u590d\u7f16\u53f7\u7684\u6ce8\u91ca\u5b9a\u4e49"]')!;
    expect(row).not.toBeNull();
    expect(row.querySelector('p')?.textContent).toContain('1');
    expect(row.querySelector('li code')?.textContent).toBe('[^1]');
    expect(row.querySelector('li')?.textContent).toContain('2');
    expect(row.querySelector('li')?.textContent).toContain('3');
    expect(row.querySelector('button')).toBeNull();
    expect(host.querySelector('button[aria-controls="import-chapter-preview"]')).not.toBeNull();
    expect(host.querySelector('#active-book')?.textContent).toBe('');
    expect(call.mock.calls.filter(([cmd]) => cmd === 'ingest_book')).toHaveLength(1);
    expect(call.mock.calls.some(([cmd]) => String(cmd).includes('relink'))).toBe(false);
  } finally {
    await act(() => root.unmount());
    Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
    call.mockReset();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it.each(['exact', 'legacy', 'invalid-index', 'over-cap'] as const)(
  'treats fenced-off ATX ordinal evidence as read-only, and preserves dirty confirmation (%s)',
  async variant => {
    const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const priorAct = scope.IS_REACT_ACT_ENVIRONMENT;
    scope.IS_REACT_ACT_ENVIRONMENT = true;
    const previousRuntime = Object.getOwnPropertyDescriptor(window, '__TAURI_INTERNALS__');
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
    const book: BookAst = { ...manuscript, source_encoding: 'UTF-8', total_blocks: 4,
      chapters: manuscript.chapters.map((chapter, index) => {
        const title = index === 0 ? '第３章 Opening' : '第五章 Next';
        return { ...chapter, title, blocks: [{ kind: 'heading', level: 1, text: title }, ...chapter.blocks] };
      }),
    };
    const original = JSON.stringify(book);
    const finding = { source_chapter_index: 1, kind: 'gap', previous: 3, current: 5, source_utf8: { start: 100, end: 116 } };
    const ordinal_review = variant === 'legacy' ? undefined
      : variant === 'over-cap' ? { total: 65, findings: Array.from({ length: 65 }, () => finding) }
      : { total: 1, findings: [variant === 'invalid-index' ? { ...finding, source_chapter_index: 2 } : finding] };
    const call = vi.mocked(invoke);
    call.mockResolvedValue({ manuscript: book, note_review, ...(ordinal_review ? { ordinal_review } : {}) });
    function DirtyHarness() {
      const { ast, setAst, loadAst, setLang, dirty } = useStudio();
      useEffect(() => { setLang('en'); loadAst({ ...manuscript, title: 'Old active manuscript' }); }, [setLang, loadAst]);
      return <><ImportWizard />
        <button id="change-active" onClick={() => setAst({ ...manuscript, title: 'Keep the unsaved manuscript' })}>Make an edit</button>
        <output id="ordinal-active-title">{ast?.title ?? ''}</output>
        <output id="ordinal-active-dirty">{String(dirty)}</output>
        <output id="ordinal-active-order">{ast?.chapters.map(chapter => chapter.title).join('|') ?? ''}</output>
      </>;
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    try {
      await act(() => root.render(<StudioProvider><DirtyHarness /></StudioProvider>));
      await act(() => host.querySelector<HTMLButtonElement>('#change-active')!.click());
      expect(host.querySelector('#ordinal-active-dirty')?.textContent).toBe('true');
      await act(() => {
        const field = host.querySelector<HTMLInputElement>('form input')!;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, 'C:/fixtures/ordinals.md');
        field.dispatchEvent(new Event('input', { bubbles: true }));
      });
      await act(() => host.querySelector<HTMLInputElement>('#import-atx-headings')!.click());
      await act(() => host.querySelector<HTMLInputElement>('#import-atx-note-review')!.click());
      await act(async () => { host.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
      expect(call.mock.calls.filter(([cmd]) => cmd === 'ingest_book')).toEqual([['ingest_book',
        { path: 'C:/fixtures/ordinals.md', headingPolicy: 'markdown_atx_hierarchy', includeNoteReview: true }]]);
      const panel = host.querySelector('#import-atx-ordinal-review');
      if (variant === 'exact') {
        expect(panel?.textContent).toContain('3 → 5');
        expect(panel?.textContent).toContain('[100, 116)');
        const locator = panel?.querySelector<HTMLButtonElement>('button[aria-controls="import-chapter-preview"]')!;
        await act(() => locator.click());
        expect(host.querySelector<HTMLSelectElement>('#import-preview-chapter')?.value).toBe('1');
        expect(document.activeElement?.id).toBe('import-preview-chapter');
      } else {
        expect(panel?.querySelector('button[aria-controls="import-chapter-preview"]') ?? null).toBeNull();
        expect(panel?.textContent ?? '').not.toContain('[100, 116)');
      }
      expect(host.querySelector('#ordinal-active-title')?.textContent).toBe('Keep the unsaved manuscript');
      expect(host.querySelector('#ordinal-active-order')?.textContent).toBe('First|Second');
      expect(host.querySelector('#ordinal-active-dirty')?.textContent).toBe('true');
      const confirm = [...host.querySelectorAll('button')].find(button => button.textContent === 'Confirm and open in Studio')!;
      await act(async () => confirm.click());
      expect(host.querySelector('#ordinal-active-title')?.textContent).toBe(book.title);
      expect(host.querySelector('#ordinal-active-order')?.textContent).toBe('第３章 Opening|第五章 Next');
      expect(JSON.stringify(book)).toBe(original);
      expect(call.mock.calls.some(([name]) => name === 'save_studio_draft' || name === 'confirm_import_note_relink')).toBe(false);
    } finally {
      await act(() => root.unmount());
      if (previousRuntime) Object.defineProperty(window, '__TAURI_INTERNALS__', previousRuntime);
      else Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
      call.mockReset();
      host.remove();
      scope.IS_REACT_ACT_ENVIRONMENT = priorAct;
    }
  },
);

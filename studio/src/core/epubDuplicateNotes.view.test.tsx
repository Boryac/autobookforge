// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { expect, it, vi } from 'vitest';
import { ImportWizard } from '../components/views/ImportWizard';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

const manuscript: BookAst = { title: 'EPUB note fixture', source_kind: 'epub', total_blocks: 3, word_count: 6, chapters: [
  {id: 'intro', title: 'Opening', blocks: [{kind: 'paragraph', text: 'Ordinary prose.'}], word_count: 2},
  {id: 'chapter', title: 'Later', blocks: [{kind: 'paragraph', text: 'Other prose.'}, {kind: 'paragraph', text: 'Original marker 乙.'}], word_count: 4},
] };
const report = { literal_fallbacks: 3, locations: [{ chapter_index: 1, block_index: 1, references: 3 }],
  locations_truncated: false, unassessed_note_members: 1 };

function Harness() {
  const { ast } = useStudio();
  return <><ImportWizard /><output id="active-manuscript">{ast?.title ?? ''}</output></>;
}

it.each([false, true])('opts into one EPUB note report and safely checks its extracted block positions (invalid=%s)', async invalid => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  const call = vi.mocked(invoke);
  call.mockResolvedValue({ manuscript, epub_note_review: invalid ? { ...report, locations: [{ chapter_index: 1, block_index: 99, references: 1 }] } : report });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => {
      const field = host.querySelector<HTMLInputElement>('form input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, 'C:/fixtures/notes.epub');
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    const choose = host.querySelector<HTMLInputElement>('#import-epub-note-review')!;
    expect(choose).not.toBeNull();
    expect(choose.checked).toBe(false);
    await act(() => choose.click());
    expect(host.querySelector<HTMLInputElement>('#import-epub-artwork')?.disabled).toBe(true);
    await act(async () => { host.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    expect(call.mock.calls.filter(([name]) => ['inspect_epub_duplicate_notes','ingest_book','inspect_epub_art'].includes(name)))
      .toEqual([['inspect_epub_duplicate_notes',{ path: 'C:/fixtures/notes.epub' }]]);
    const review = host.querySelector('#epub-duplicate-note-review')!;
    expect(review).not.toBeNull();
    const jump = review.querySelector<HTMLButtonElement>('button[aria-controls="import-chapter-preview"]');
    if (invalid) {
      expect(jump).toBeNull();
      expect(review.getAttribute('data-available')).toBe('false');
    } else {
      expect(review.textContent).toContain('3');
      expect(review.querySelector('p[role="status"]')).not.toBeNull();
      expect(jump).not.toBeNull();
      await act(() => jump!.click());
      expect(host.querySelector<HTMLSelectElement>('#import-preview-chapter')?.value).toBe('1');
      expect(host.querySelector('#import-extracted-block-text')?.textContent).toBe('Original marker 乙.');
    }
    expect(host.querySelector('#active-manuscript')?.textContent).toBe('');
    expect(call.mock.calls.some(([name]) => name === 'save_studio_draft')).toBe(false);
  } finally {
    await act(() => root.unmount());
    Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
    call.mockReset();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

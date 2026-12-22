// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ImportWizard } from '../components/views/ImportWizard';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

vi.mock('../ipc', async importOriginal => {
  const actual = await importOriginal<typeof import('../ipc')>();
  return { ...actual, isTauri: () => true };
});
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

function Harness() {
  const { ast } = useStudio();
  return <><ImportWizard /><output id="current-book">{ast?.title ?? ''}</output></>;
}

it('opts into one selected Markdown ATX import, keeps review corrective, and does not open rejected input', async () => {
  const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const heading = '\u5c0f\u8282';
  const chapter = { id: 'ch0', title: 'Chapter 1', blocks: [{ kind: 'heading' as const, level: 2, text: heading }], word_count: 2 };
  const parsed: BookAst = { title: 'Exact ATX', source_kind: 'markdown', chapters: [chapter], total_blocks: 1, word_count: 2 };
  const ingest = vi.spyOn(api, 'ingestBook')
    .mockResolvedValueOnce({ ...parsed, title: 'Legacy Markdown' })
    .mockRejectedValueOnce(new Error('ATX heading import: unsupported fenced source'))
    .mockResolvedValueOnce(parsed);
  const art = vi.spyOn(api, 'inspectEpubArt');
  const save = vi.spyOn(api, 'saveStudioDraft');
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const enter = (value: string) => {
    const input = element.querySelector<HTMLInputElement>('form input:not([type=checkbox])')!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const submit = () => element.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  const option = () => element.querySelector<HTMLInputElement>('#import-atx-headings');
  const active = () => element.querySelector('#current-book')!.textContent;
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    await act(() => enter('C:/fixtures/book.txt'));
    expect(option()).toBeNull();
    await act(() => enter('C:/fixtures/book.md'));
    expect(option()?.checked).toBe(false);
    await act(async () => { submit(); });
    expect(ingest.mock.calls[0]).toEqual(['C:/fixtures/book.md']);
    expect(active()).toBe('');
    await act(() => element.querySelector<HTMLButtonElement>('#import-review-back')!.click());
    await act(() => option()!.click());
    await act(async () => { submit(); });
    expect(ingest.mock.calls[1]).toEqual(['C:/fixtures/book.md', 'markdown_atx_hierarchy']);
    expect(element.querySelector('[role=alert]')?.textContent).toContain('unsupported fenced source');
    expect(active()).toBe('');
    expect(element.querySelector('.btn-vermilion')).toBeNull();

    await act(() => enter('C:/fixtures/corrected.markdown'));
    expect(option()?.checked).toBe(false);
    await act(() => option()!.click());
    await act(async () => { submit(); });
    expect(ingest.mock.calls[2]).toEqual(['C:/fixtures/corrected.markdown', 'markdown_atx_hierarchy']);
    expect(element.textContent).toContain('##');
    expect(element.textContent).toContain(heading);
    expect(active()).toBe('');
    await act(() => element.querySelector<HTMLButtonElement>('.btn-vermilion')!.click());
    expect(active()).toBe('Exact ATX');
    expect(ingest).toHaveBeenCalledTimes(3);
    expect(art).not.toHaveBeenCalled();
    expect(save).not.toHaveBeenCalled();
  } finally {
    await act(() => root.unmount());
    element.remove();
    vi.restoreAllMocks();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
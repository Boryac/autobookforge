// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ReaderCompare } from '../components/views/ReaderCompare';
import { StudioProvider, useStudio } from '../state/store';
import { readerPreviewWindow, READER_PREVIEW_ROWS, READER_PREVIEW_START, READER_PREVIEW_UNITS } from './readerPreviewWindow';
import type { BlockDto } from '../types';

it('maps the same paragraph fraction, preserves identical blocks, and rejects queued work after a same-chapter edit', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previousAct = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const callbacks = new Map<number, FrameRequestCallback>();
  let frame = 0;
  const request = vi.spyOn(window, 'requestAnimationFrame').mockImplementation(callback => {
    callbacks.set(++frame, callback); return frame;
  });
  const cancel = vi.spyOn(window, 'cancelAnimationFrame').mockImplementation(() => {});
  const original: BlockDto[] = ['First', 'Second', 'Third'].map(text => ({ kind: 'paragraph', text }));
  const render = (blocks: BlockDto[]) => act(() => root.render(<StudioProvider><ReaderCompare blocks={blocks} /></StudioProvider>));
  const bounds = (top: number, bottom: number) =>
    ({ top, bottom, left: 0, right: 100, x: 0, y: top, width: 100, height: bottom - top, toJSON: () => ({}) });
  try {
    await render(original);
    const panes = [...host.querySelectorAll<HTMLDivElement>('[role="region"]')];
    expect(panes).toHaveLength(3);
    panes.forEach((pane, index) => {
      const size = (index + 1) * 100;
      Object.defineProperties(pane, { scrollHeight: { value: 900 }, clientHeight: { value: 100 } });
      vi.spyOn(pane, 'getBoundingClientRect').mockImplementation(() => bounds(0, 100));
      pane.querySelectorAll('[data-reader-block]').forEach((block, i) => {
        vi.spyOn(block, 'getBoundingClientRect').mockImplementation(() => bounds(i * size - pane.scrollTop, (i + 1) * size - pane.scrollTop));
      });
    });
    const positions = () => panes.map(pane => pane.scrollTop);
    const scroll = (position: number) => act(() => {
      panes[0].scrollTop = position;
      panes[0].dispatchEvent(new Event('scroll'));
    });
    await scroll(150);
    const first = frame;
    await act(() => callbacks.get(first)!(0));
    expect(positions()).toEqual([150, 300, 450]);
    await render(original.map(block => ({ ...block })));
    expect(positions()).toEqual([150, 300, 450]);
    await scroll(170);
    const stale = frame;
    await render([{ ...original[0], text: 'Edited first' }, original[2], original[1]]);
    expect(cancel).toHaveBeenCalledWith(stale);
    expect(positions()).toEqual([0, 0, 0]);
    expect(panes[0].textContent).toContain('Edited first');
    // Deliver even though canceled, to model a callback already retained by the host.
    const before = request.mock.calls.length;
    await act(() => callbacks.get(stale)!(0));
    expect(positions()).toEqual([0, 0, 0]);
    expect(request).toHaveBeenCalledTimes(before);
    await scroll(120);
    const current = frame;
    await act(() => callbacks.get(current)!(0));
    expect(positions()).toEqual([120, 240, 360]);
  } finally {
    await act(() => root.unmount());
    vi.restoreAllMocks();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previousAct;
  }
});


it('shares bounded reader windows, preserving Unicode, translation order and exact continuation', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const prefix = 'x'.repeat(READER_PREVIEW_UNITS - 1);
  const tail = '😀 original end';
  const source: BlockDto[] = [
    { kind: 'heading', level: 2, text: prefix + tail, translation: 'Arabic translation' },
    ...Array.from({ length: READER_PREVIEW_ROWS + 2 }, (_, index) =>
      ({ kind: 'paragraph' as const, text: `Original row ${index + 1}` })),
  ];
  function Harness({ rows }: { rows: BlockDto[] }) {
    const { setLang, setOptions } = useStudio();
    useEffect(() => { setLang('en'); setOptions({ enable_bilingual: true }); }, [setLang, setOptions]);
    return <ReaderCompare blocks={rows} />;
  }
  const render = (rows: BlockDto[]) => act(async () => root.render(<StudioProvider><Harness rows={rows} /></StudioProvider>));
  const panes = () => [...host.querySelectorAll<HTMLDivElement>('[role="region"]')];
  const blocks = (pane: HTMLDivElement) => [...pane.querySelectorAll('[data-reader-block]')];
  const control = (label: string) => [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === label)!;
  try {
    await render(source);
    expect(panes().map(pane => blocks(pane).length)).toEqual([1, 1, 1]);
    expect(panes().map(pane => blocks(pane)[0].querySelector('h3')?.textContent)).toEqual([prefix, prefix, prefix]);
    expect(host.textContent).not.toContain('original end');
    panes().forEach(pane => { pane.scrollTop = 42; });
    await act(async () => control('Next section').click());
    expect(panes().map(pane => pane.scrollTop)).toEqual([0, 0, 0]);
    expect(host.textContent).toContain('source block 1 (continued)');
    for (const pane of panes()) {
      const rows = blocks(pane);
      expect(rows).toHaveLength(READER_PREVIEW_ROWS);
      expect(rows[0].textContent).toBe(tail);
      expect(rows[0].querySelector('h3')).toBeNull();
      expect(rows[1].querySelector('[aria-label="Translation"][dir="auto"]')?.textContent).toBe('Arabic translation');
      expect(rows[2].textContent).toBe('Original row 1');
    }
    await act(async () => control('Previous section').click());
    expect(host.textContent).not.toContain('original end');
    await act(async () => control('Next section').click());
    await render([{ kind: 'paragraph', text: 'Replacement chapter' }]);
    expect(panes().map(pane => pane.textContent)).toEqual(Array(3).fill('Replacement chapter'));
    expect(control('Previous section')).toBeUndefined();
    expect(source[0].text).toBe(prefix + tail);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

it('never divides CRLF at the page edge or drops source text', () => {
  const before = 'z'.repeat(READER_PREVIEW_UNITS - 1);
  const text = before + '\r\nend';
  const source: BlockDto[] = [{ kind: 'paragraph', text }];
  const first = readerPreviewWindow(source, READER_PREVIEW_START, false);
  expect(first.rows[0].text).toBe(before);
  expect(first.next).toEqual({ index: 0, offset: before.length, translation: false });
  const last = readerPreviewWindow(source, first.next!, false);
  expect(last.rows[0].text).toBe('\r\nend');
  expect(last.next).toBeUndefined();
});

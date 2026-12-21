// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ReaderCompare } from '../components/views/ReaderCompare';
import { StudioProvider } from '../state/store';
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

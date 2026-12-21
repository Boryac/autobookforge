// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { App } from '../App';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('exports EPUB from Studio without overwriting a PDF-only Quick selection', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const draft: BookAst = { title: 'Format fixture', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };
  const preflight = vi.spyOn(api, 'preflight').mockResolvedValue({
    ready: true, summary: { errors: 0, warns: 0, ok: 1 }, checks: [],
  });
  const build = vi.spyOn(api, 'buildFromAst').mockImplementation(async (_draft, options) => ({
    book_title: draft.title, chapters: 0, blocks: 0, cache_hit: false, changed_chapters: 0,
    artworks: [], cost_tier: 'L0', estimated_cost_micros: 0, elapsed_ms: 1,
    epub: options.formats.includes('epub') ? 'fixture.epub' : undefined,
    pdf: options.formats.includes('pdf') ? 'fixture.pdf' : undefined,
  }));
  function Harness() {
    const { loadAst, setOptions, options } = useStudio();
    return h('div', null,
      h('button', { id: 'quick-pdf', onClick: () => { loadAst(draft); setOptions({ formats: ['pdf'] }); } }),
      h('span', { id: 'shared-formats' }, options.formats.join(',')),
      h(App));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    const modes = host.querySelectorAll<HTMLButtonElement>('.abf-modes button');
    expect(modes[0].getAttribute('aria-selected')).toBe('true');
    await act(async () => { host.querySelector<HTMLButtonElement>('#quick-pdf')!.click(); });
    expect(host.querySelector('#shared-formats')?.textContent).toBe('pdf');
    await act(async () => { modes[1].click(); });
    const inspector = host.querySelector('.abf-col.inspector')!;
    await act(async () => { inspector.querySelectorAll<HTMLButtonElement>('[role="tab"]')[1].click(); });
    await act(async () => { inspector.querySelector<HTMLButtonElement>('.abf-preflight button.primary')!.click(); });
    expect(preflight).toHaveBeenCalledOnce();
    expect(build).not.toHaveBeenCalled();
    const [, manualOptions] = preflight.mock.calls[0];
    expect(manualOptions.formats).toEqual(['epub']);
    preflight.mockClear();
    await act(async () => { host.querySelector<HTMLButtonElement>('.abf-studio-toolbar button.primary')!.click(); });
    expect(preflight).toHaveBeenCalledOnce();
    expect(build).toHaveBeenCalledOnce();
    const [, checkOptions] = preflight.mock.calls[0];
    expect(build.mock.calls[0][1]).toBe(checkOptions);
    expect(checkOptions).toEqual(manualOptions);
    expect(host.querySelector('.abf-studio-export-receipt code')?.textContent).toBe('fixture.epub');
    await act(async () => { modes[0].click(); });
    expect(host.querySelector('#shared-formats')?.textContent).toBe('pdf');
  } finally {
    await act(() => root.unmount());
    host.remove();
    vi.restoreAllMocks();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

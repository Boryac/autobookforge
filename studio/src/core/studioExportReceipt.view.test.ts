// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst, BuildReportDto } from '../types';

const draft: BookAst = { title: 'Receipt fixture', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };
const report: BuildReportDto = {
  book_title: draft.title, chapters: 0, blocks: 0, cache_hit: false, changed_chapters: 0,
  artworks: [], cost_tier: 'L0', estimated_cost_micros: 0, elapsed_ms: 1,
};
const path = 'D:\\synthetic book output\\精校稿.epub';

async function withStudio(run: (ui: {
  output: () => HTMLOutputElement | null;
  start: () => Promise<void>;
  changeOptions: () => void;
  finish: (value: BuildReportDto) => void;
}) => Promise<void>) {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  let done!: (value: BuildReportDto) => void;
  vi.spyOn(api, 'preflight').mockResolvedValue({
    ready: true, summary: { errors: 0, warns: 0, ok: 1 }, checks: [],
  });
  const build = vi.spyOn(api, 'buildFromAst').mockImplementation(() => new Promise(resolve => { done = resolve; }));
  function Harness() {
    const { loadAst, setOptions } = useStudio();
    return h('div', null,
      h('button', { id: 'load-draft', onClick: () => loadAst(draft) }),
      h('button', { id: 'change-receipt-settings', onClick: () => setOptions({ commercial: true }) }),
      h(StudioMode));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => { host.querySelector<HTMLButtonElement>('#load-draft')!.click(); });
    await run({
      output: () => host.querySelector<HTMLOutputElement>('.abf-studio-export-receipt'),
      start: async () => {
        await act(async () => { host.querySelector<HTMLButtonElement>('.abf-studio-toolbar button.primary')!.click(); });
        expect(build).toHaveBeenCalledOnce();
      },
      changeOptions: () => host.querySelector<HTMLButtonElement>('#change-receipt-settings')!.click(),
      finish: value => done(value),
    });
  } finally {
    await act(() => root.unmount());
    host.remove();
    vi.restoreAllMocks();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
}

it('displays the exact returned EPUB path, then clears it when settings change', () => withStudio(async ui => {
  await ui.start();
  expect(ui.output()).toBeNull();
  await act(async () => ui.finish({ ...report, epub: path }));
  expect(ui.output()?.querySelector('code')?.textContent).toBe(path);
  expect(ui.output()?.querySelector('small')?.textContent).toBe('\u5bfc\u51fa\u4e0d\u4ee3\u8868\u83b7\u51c6\u51fa\u7248\u3002\u672c\u6b21\u672a\u6267\u884c EPUBCheck\u3001\u9605\u8bfb\u5668\u5b9e\u673a\u6216\u5370\u5237\u9a8c\u8bc1\u3002');
  await act(async () => ui.changeOptions());
  expect(ui.output()).toBeNull();
}));

it('does not show a late receipt for an outdated build', () => withStudio(async ui => {
  await ui.start();
  await act(async () => {
    ui.changeOptions();
    ui.finish({ ...report, epub: path });
  });
  expect(ui.output()).toBeNull();
}));

it('does not assume an EPUB path when no path was returned', () => withStudio(async ui => {
  await ui.start();
  await act(async () => ui.finish(report));
  expect(ui.output()).toBeNull();
}));

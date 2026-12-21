// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { api } from '../ipc';
import { PreflightCanvas } from '../components/views/Preflight';
import { useStudio, StudioProvider } from '../state/store';
import type { BookAst } from '../types';

vi.mock('../ipc', async importOriginal => {
  const actual = await importOriginal<typeof import('../ipc')>();
  return { ...actual, isTauri: () => true };
});
const fixture: BookAst = { title: 'Fixture', source_kind: 'txt', total_blocks: 2, word_count: 4,
  chapters: ['a','b'].map(id => ({ id, title: 'Same label', word_count: 2, blocks: [{ kind: 'paragraph', text: id }] })),
  studio_volumes: [{ id: 'vol-a', name: 'A', chapter_ids: ['b'] }],
};
function Harness() {
  const { loadAst, setOptions } = useStudio();
  useEffect(() => { loadAst(fixture); }, [loadAst]);
  return <><button id="new" onClick={() => loadAst({ ...fixture, title: 'Another manuscript' })}>Switch manuscript</button>
    <button id="pdf" onClick={() => setOptions({ formats: ['pdf'] })}>Use PDF only</button><PreflightCanvas /></>;
}
it('exports EPUB volume headings from real Preflight only after a per-manuscript desktop opt-in', async () => {
  const g = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const old = g.IS_REACT_ACT_ENVIRONMENT;
  g.IS_REACT_ACT_ENVIRONMENT = true;
  vi.spyOn(api, 'preflight').mockResolvedValue({ ready: true, checks: [], summary: { ok: 0, errors: 0, warns: 0 } });
  const exportAst = vi.spyOn(api, 'buildFromAst').mockResolvedValue({
    book_title: 'Fixture', chapters: 2, blocks: 2, cache_hit: false, changed_chapters: 2,
    artworks: [], cost_tier: 'L0', estimated_cost_micros: 0, epub: 'fixture.epub', elapsed_ms: 0,
  });
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const opt = () => [...element.querySelectorAll('label')]
    .find(label => label.textContent?.includes('在 EPUB 目录中显示卷标题'))?.querySelector<HTMLInputElement>('input');
  const exportButton = () => [...element.querySelectorAll('button')].find(b => b.textContent?.includes('签发并导出生产包'))!;
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    expect(opt()?.checked).toBe(false);
    await act(async () => { exportButton().click(); });
    expect(exportAst.mock.calls[0][1].epub_volume_toc ?? false).toBe(false);
    await act(async () => opt()!.click());
    await act(async () => { exportButton().click(); });
    expect(exportAst.mock.calls[1][0].studio_volumes).toEqual(fixture.studio_volumes);
    expect(exportAst.mock.calls[1][0].chapters.map(c => c.id)).toEqual(['a','b']);
    expect(exportAst.mock.calls[1][1].epub_volume_toc).toBe(true);
    await act(async () => { element.querySelector<HTMLButtonElement>('#new')!.click(); });
    expect(opt()?.checked).toBe(false);
    await act(async () => { element.querySelector<HTMLButtonElement>('#pdf')!.click(); });
    expect(opt()).toBeUndefined();
  } finally {
    await act(() => root.unmount());
    element.remove();
    vi.restoreAllMocks();
    g.IS_REACT_ACT_ENVIRONMENT = old;
  }
});


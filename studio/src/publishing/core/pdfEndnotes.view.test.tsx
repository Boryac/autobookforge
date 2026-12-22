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
const fixture: BookAst = {
  title: 'PDF fixture', source_kind: 'txt', total_blocks: 2, word_count: 4,
  chapters: [{ id: 'a', title: 'First', word_count: 4, blocks: [{ kind: 'paragraph', text: 'A [^1].' },
    { kind: 'paragraph', text: '[^1]: A note.' }] }],
  studio_volumes: [{ id: 'vol-a', name: 'Volume A', chapter_ids: ['a'] }],
};
function Harness() {
  const { loadAst, setOptions } = useStudio();
  useEffect(() => { loadAst(fixture); setOptions({ formats: ['epub','pdf'] }); }, [loadAst, setOptions]);
  return <><button id="new" onClick={() => loadAst({ ...fixture, title: 'Another PDF manuscript' })}>Switch manuscript</button>
    <button id="epub-only" onClick={() => setOptions({ formats: ['epub'] })}>Use EPUB only</button><PreflightCanvas /></>;
}

it('reports an unavailable Typst capability without blocking ordinary export, then only requests PDF notes after explicit opt-in', async () => {
  const g = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const old = g.IS_REACT_ACT_ENVIRONMENT;
  g.IS_REACT_ACT_ENVIRONMENT = true;
  let available = false;
  vi.spyOn(api, 'preflight').mockImplementation(async () => ({ ready: true, checks: [],
    summary: { ok: 0, errors: 0, warns: 0 }, pdf_typst_on_path: available }));
  const build = vi.spyOn(api, 'buildFromAst').mockResolvedValue({
    book_title: 'PDF fixture', chapters: 1, blocks: 2, cache_hit: false, changed_chapters: 1,
    artworks: [], cost_tier: 'L0', estimated_cost_micros: 0, epub: 'fixture.epub', pdf: 'fixture.pdf', elapsed_ms: 0,
  });
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const option = (label: string) => [...element.querySelectorAll('label')]
    .find(node => node.textContent?.includes(label))?.querySelector<HTMLInputElement>('input');
  const endnotes = () => option('在 PDF 末尾集中显示全书尾注');
  const exportButton = () => [...element.querySelectorAll('button')].find(b => b.textContent?.includes('检查并导出到本地'))!;
  const next = () => element.querySelector<HTMLButtonElement>('#new')!.click();
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    expect(endnotes()?.disabled).toBe(true);
    expect(element.textContent).toContain('普通 PDF 导出不受影响');
    expect(exportButton().disabled).toBe(false);
    await act(async () => exportButton().click());
    expect(build.mock.calls[0][1].pdf_book_endnotes ?? false).toBe(false);

    available = true;
    await act(async () => next());
    expect(endnotes()?.disabled).toBe(false);
    expect(endnotes()?.checked).toBe(false);
    expect(element.textContent).toContain('已在 PATH 找到 Typst');
    await act(async () => endnotes()!.click());
    await act(async () => option('在 EPUB 目录中显示卷标题')!.click());
    await act(async () => exportButton().click());
    expect(build.mock.calls[1][1]).toMatchObject({ pdf_book_endnotes: true, epub_volume_toc: true });
    expect(build.mock.calls[1][0].studio_volumes).toEqual(fixture.studio_volumes);
    await act(async () => next());
    expect(endnotes()?.checked).toBe(false);
    await act(async () => element.querySelector<HTMLButtonElement>('#epub-only')!.click());
    expect(endnotes()).toBeUndefined();
  } finally {
    await act(() => root.unmount());
    element.remove();
    vi.restoreAllMocks();
    g.IS_REACT_ACT_ENVIRONMENT = old;
  }
});


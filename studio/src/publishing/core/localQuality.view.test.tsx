// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { api, isTauri } from '../ipc';
import { OverviewCanvas } from '../components/views/Overview';
import { PreflightCanvas } from '../components/views/Preflight';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst, BuildReportDto } from '../types';
vi.mock('../ipc', async importOriginal => {
  const actual = await importOriginal<typeof import('../ipc')>();
  return { ...actual, isTauri: vi.fn(() => true) };
});
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

const fixture: BookAst = { title: 'Local quality fixture', source_kind: 'txt', total_blocks: 1, word_count: 4,
  chapters: [{ id: 'stable', title: 'Fixture', word_count: 4, blocks: [{ kind: 'paragraph', text: 'Cafe\u0301 prose.' }] }] };
function Harness() {
  const { loadAst, view, setView, ast, dirty } = useStudio();
  useEffect(() => { loadAst(fixture); }, [loadAst]);
  return <><button id="go-preflight" onClick={() => setView('preflight')}>Preflight</button>
    {view === 'preflight' ? <PreflightCanvas /> : <OverviewCanvas />}
    <output>{JSON.stringify({ text: ast?.chapters[0].blocks[0].text, dirty })}</output></>;
}
it('defaults Desktop overview export to offline editorial, leaves the active manuscript untouched, and honors Standard in Preflight', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const old = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const build = vi.spyOn(api, 'buildFromAst').mockImplementation(async (_, options) => {
    const report: BuildReportDto = { book_title: fixture.title, chapters: 1, blocks: 1, cache_hit: false, changed_chapters: 1,
      artworks: [], cost_tier: 'L0', estimated_cost_micros: 0, epub: 'output/Fixture.epub', elapsed_ms: 1 };
    if (!options.local_quality) return report;
    return { ...report, epub: 'output/local-quality/fresh/Fixture.epub', output_dir: 'output/local-quality/fresh',
      local_quality: { workflow_version: 'abf-local-quality-v2', bounded_skips: 0, normalization_count: 1,
        review: { total: 70, scanned_blocks: 89, non_paragraph: 12, source_protection: 3, structured_or_ambiguous: 4,
          budget: 2, coverage_limited: true, items_truncated: true },
        preflight_warning_count: 2, designed_chapters: 1, epub_editorial: true, pdf_standard_layout: true,
        audit_path: 'output/local-quality/fresh/quality-audit.json' } };
  });
  vi.spyOn(api, 'bookBi').mockResolvedValue({ title: fixture.title, chapters: [], total_chars: 0,
    total_paragraphs: 0, dialogue_ratio: 0, readability: 0, rhythm: '', repeated_paragraphs: [], suggestions: [] });
  vi.spyOn(api, 'preflight').mockResolvedValue({ checks: [], summary: { errors: 0, warns: 0, ok: 0 }, ready: true });
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const mode = () => element.querySelector<HTMLSelectElement>('section[aria-label="出版流程"] select');
  const selectStandard = () => { mode()!.value = 'standard'; mode()!.dispatchEvent(new Event('change', { bubbles: true })); };
  const quick = () => element.querySelector<HTMLButtonElement>('#ov-dropzone ~ button.btn-vermilion')!;
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    expect(mode()?.value).toBe('local');
    const active = element.querySelector('output')?.textContent;
    await act(async () => quick().click());
    expect(build.mock.calls[0][1].local_quality).toBe(true);
    expect(element.textContent).toContain('规范化 1 处；预检提醒 2 条');
    expect(element.textContent).toContain('quality-audit.json');
    expect(element.textContent).toContain('待审 70 条，未自动修改');
    expect(element.textContent).toContain('另有 2 块未扫描');
    expect(element.textContent).toContain('只列出前 64 条定位');
    expect(element.querySelector('output')?.textContent).toBe(active);
    await act(async () => { element.querySelector<HTMLButtonElement>('#go-preflight')!.click(); });
    expect(mode()?.value).toBe('local');
    await act(async () => selectStandard());
    const sign = [...element.querySelectorAll('button')].find(b => b.textContent?.includes('检查并导出到本地'))!;
    await act(async () => sign.click());
    expect(build.mock.calls[1][1].local_quality).toBe(false);
    expect(element.querySelector('output')?.textContent).toBe(active);
    expect(element.textContent).not.toContain('quality-audit.json');
  } finally {
    await act(async () => root.unmount()); element.remove(); env.IS_REACT_ACT_ENVIRONMENT = old; vi.restoreAllMocks();
  }
});

it('does not label a browser mock as real production output', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const old = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const desktop = vi.mocked(isTauri).mockReturnValue(false);
  const build = vi.spyOn(api, 'buildFromAst');
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    expect(element.querySelector('section[aria-label="出版流程"]')).toBeNull();
    const quick = element.querySelector<HTMLButtonElement>('#ov-dropzone ~ button.btn-vermilion')!;
    expect(quick.disabled).toBe(true);
    expect(element.textContent).toContain('真实离线精排和文件导出请使用桌面版');
    await act(() => quick.click());
    expect(build).not.toHaveBeenCalled();
  } finally {
    await act(async () => root.unmount()); element.remove(); env.IS_REACT_ACT_ENVIRONMENT = old;
    desktop.mockReturnValue(true); vi.restoreAllMocks();
  }
});


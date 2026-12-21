// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { QuickMode } from '../components/QuickMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { AssetsReportDto, BookAst, BuildReportDto, PreflightReport } from '../types';

const draft: BookAst = { title: 'Quick build fixture', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };
const accepted: PreflightReport = { ready: true, summary: { errors: 0, warns: 0, ok: 1 }, checks: [] };
const blocked: PreflightReport = { ...accepted, summary: { errors: 1, warns: 0, ok: 0 }, checks: [
  { id: 'fixture', severity: 'error', label: 'Fixture blocker', detail: 'Fix the source first' },
] };
const assets: AssetsReportDto = { tier: 'L1', notes: '', total_cost_micros: 0, plans: [], allowed: 0, isolated: 0, isolated_ids: [], museum: [], curated_count: 0 };
const receipt: BuildReportDto = { book_title: draft.title, epub: 'fixture.epub', chapters: 0, blocks: 0, cache_hit: false,
  changed_chapters: 0, artworks: [], cost_tier: 'L1', estimated_cost_micros: 0, elapsed_ms: 1 };

it.each(['accepted', 'pick PDF after clearing formats', 'blocked', 'encoding blocked', 'draft changed', 'options changed', 'late receipt', 'preflight error', 'build error'] as const)(
  'allows only an exact checked Quick Mode export: %s', async variant => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prior = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    vi.spyOn(api, 'ingestBook').mockResolvedValue(draft);
    let finishCheck!: (value: PreflightReport) => void;
    let finishBuild!: (value: BuildReportDto) => void;
    let rejectCheck!: (reason: string) => void;
    let rejectBuild!: (reason: string) => void;
    const check = vi.spyOn(api, 'preflight').mockImplementation(() => new Promise((resolve, reject) => { finishCheck = resolve; rejectCheck = reject; }));
    const build = vi.spyOn(api, 'buildFromAst').mockImplementation(() => new Promise((resolve, reject) => { finishBuild = resolve; rejectBuild = reject; }));
    const plan = vi.spyOn(api, 'planAssets').mockResolvedValue(assets);
    function Harness() {
      const { ast, setAst, setOptions, error, report } = useStudio();
      return h('div', null, h(QuickMode),
        h('button', { id: 'edit', onClick: () => ast && setAst({ ...ast, title: 'New draft' }) }),
        h('button', { id: 'options', onClick: () => setOptions({ out_dir: 'new-output' }) }),
        h('output', { id: 'error' }, error), h('output', { id: 'report' }, report?.epub));
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const primary = () => host.querySelector<HTMLButtonElement>('.abf-quick button.primary')!;
    try {
      await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(async () => { primary().click(); });
      if (variant === 'accepted') {
        const classic = Array.from(host.querySelectorAll<HTMLButtonElement>('button.abf-card')).find(
          button => button.querySelector('strong')?.textContent === '古典',
        )!;
        expect(classic.textContent).toContain('衬线 · 暖纸色');
        expect(classic.textContent).not.toContain('竖排');
        await act(async () => { classic.click(); });
      }
      await act(async () => { primary().click(); });
      if (variant === 'pick PDF after clearing formats') {
        const formats = host.querySelectorAll<HTMLInputElement>('.abf-checks input[type="checkbox"]');
        const epub = formats[0];
        const pdf = formats[1];
        expect([epub.checked, pdf.checked]).toEqual([true, false]);
        await act(async () => { epub.click(); });
        expect([epub.checked, pdf.checked]).toEqual([false, false]);
        expect(primary().disabled).toBe(true);
        const reason = primary().getAttribute('aria-describedby');
        expect(reason && document.getElementById(reason)?.textContent).toBe('请选择至少一种输出格式（EPUB 或 PDF）。');
        await act(async () => { primary().click(); });
        expect(check).not.toHaveBeenCalled();
        expect(build).not.toHaveBeenCalled();
        expect(plan).not.toHaveBeenCalled();
        await act(async () => { pdf.click(); });
        expect(primary().disabled).toBe(false);
      }
      expect(check).not.toHaveBeenCalled();
      await act(async () => { primary().click(); });
      expect(check).toHaveBeenCalledTimes(1);
      expect(build).not.toHaveBeenCalled();
      expect(plan).not.toHaveBeenCalled();
      await act(async () => {
        if (variant === 'draft changed') host.querySelector<HTMLButtonElement>('#edit')!.click();
        if (variant === 'options changed') host.querySelector<HTMLButtonElement>('#options')!.click();
        if (variant === 'preflight error') rejectCheck('native preflight unavailable');
        else if (variant === 'encoding blocked') finishCheck({ ...blocked, checks: [
          { id: 'encoding.replacement', severity: 'error', label: '编码完整性', detail: '发现 2 个替换字符（U+FFFD）。' },
        ] });
        else finishCheck(variant === 'blocked' ? blocked : accepted);
      });
      if (variant === 'accepted' || variant === 'pick PDF after clearing formats' || variant === 'late receipt' || variant === 'build error') {
        expect(build).toHaveBeenCalledTimes(1);
        expect(build.mock.calls[0][0]).toBe(check.mock.calls[0][0]);
        expect(build.mock.calls[0][1]).toBe(check.mock.calls[0][1]);
        expect(build.mock.calls[0][1].formats).toEqual(variant === 'pick PDF after clearing formats' ? ['pdf'] : ['epub']);
        if (variant === 'accepted') expect(build.mock.calls[0][1]).toMatchObject({ preset: 'classic', vertical: false });
        expect(plan).toHaveBeenCalledTimes(1);
        await act(async () => {
          if (variant === 'late receipt') host.querySelector<HTMLButtonElement>('#options')!.click();
          if (variant === 'build error') rejectBuild('output directory is not writable');
          else finishBuild(variant === 'pick PDF after clearing formats' ? { ...receipt, epub: undefined, pdf: 'fixture.pdf' } : receipt);
        });
      } else {
        expect(build).not.toHaveBeenCalled();
        expect(plan).not.toHaveBeenCalled();
      }
      expect(host.querySelector('#report')?.textContent).toBe(variant === 'accepted' ? 'fixture.epub' : '');
      if (variant === 'pick PDF after clearing formats') expect(host.querySelector('.abf-report')?.textContent).toContain('fixture.pdf');
      if (variant === 'blocked') expect(host.querySelector('#error')?.textContent).toContain('Fix the source first');
      if (variant === 'encoding blocked') {
        const error = host.querySelector('#error')?.textContent ?? '';
        expect(error).toContain('编码完整性 — 发现 2 个替换字符（U+FFFD）。');
        expect(error).toContain('另存为 UTF-8');
        expect(error).toContain('重新导入');
      }
      if (variant === 'preflight error' || variant === 'build error') {
        expect(host.querySelector('#error')?.textContent).toBe(variant === 'preflight error'
          ? '预检失败：native preflight unavailable'
          : '生成失败：output directory is not writable');
        expect(primary().disabled).toBe(false);
      }
    } finally {
      await act(() => root.unmount());
      vi.restoreAllMocks();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    }
  },
);

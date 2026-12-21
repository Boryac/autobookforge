// @vitest-environment jsdom
import { act, createElement as h, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { QuickMode } from '../components/QuickMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { AssetsReportDto, BookAst, BuildReportDto, PreflightReport } from '../types';

const draft: BookAst = { title: 'Asset-plan fixture', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };
const checked: PreflightReport = { ready: true, summary: { errors: 0, warns: 0, ok: 1 }, checks: [] };
const receipt: BuildReportDto = {
  book_title: draft.title, epub: 'synthetic/fixture.epub', pdf: 'synthetic/fixture.pdf',
  chapters: 0, blocks: 0, cache_hit: false, changed_chapters: 0, artworks: [],
  cost_tier: 'L1', estimated_cost_micros: 0, elapsed_ms: 1,
};

it.each(['current', 'superseded', 'build failed', 'build finishes first', 'late estimate failure', 'late obsolete estimate', 'closed receipt'] as const)(
  'keeps a real Quick export independent of optional asset planning: %s',
  async variant => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prev = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    vi.spyOn(api, 'ingestBook').mockResolvedValue(draft);
    vi.spyOn(api, 'preflight').mockResolvedValue(checked);
    let finishBuild!: (report: BuildReportDto) => void;
    let failPlan!: (reason: string) => void;
    let finishPlan!: (report: AssetsReportDto) => void;
    let failBuild!: (reason: string) => void;
    const build = vi.spyOn(api, 'buildFromAst').mockImplementation(() => new Promise((resolve, reject) => { finishBuild = resolve; failBuild = reject; }));
    const plan = vi.spyOn(api, 'planAssets').mockImplementation(() => new Promise((resolve, reject) => { finishPlan = resolve; failPlan = reject; }));
    function Harness() {
      const { busy, error, setOptions } = useStudio();
      useEffect(() => { setOptions({ formats: ['epub', 'pdf'] }); }, [setOptions]);
      return h('div', null, h(QuickMode),
        h('button', { id: 'update-options', onClick: () => setOptions({ out_dir: 'different-output' }) }),
        h('output', { id: 'busy' }, String(busy)),
        h('output', { id: 'error' }, error));
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const primary = () => host.querySelector<HTMLButtonElement>('.abf-quick button.primary')!;
    try {
      await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(async () => { primary().click(); });
      await act(async () => { primary().click(); });
      await act(async () => { primary().click(); });
      expect(build).toHaveBeenCalledTimes(1);
      expect(plan).toHaveBeenCalledTimes(1);
      expect(host.querySelector('#busy')?.textContent).toBe('true');

      if (variant === 'build failed') {
        await act(async () => failBuild('synthetic build failed'));
        expect(host.querySelector('#busy')?.textContent).toBe('false');
        expect(host.querySelector('#error')?.textContent).toBe('生成失败：synthetic build failed');
        await act(async () => failPlan('synthetic planner offline'));
        expect(host.querySelector('#error')?.textContent).toBe('生成失败：synthetic build failed');
        expect(host.querySelector('.abf-report')).toBeNull();
        return;
      }

      if (variant === 'build finishes first' || variant === 'late estimate failure' || variant === 'late obsolete estimate' || variant === 'closed receipt') {
        await act(async () => finishBuild(receipt));
        expect(host.querySelector('.abf-report')?.textContent ?? '').toContain('synthetic/fixture.epub');
        expect(host.querySelector('.abf-report')?.textContent ?? '').toContain('synthetic/fixture.pdf');
        expect(host.querySelector('.abf-report')?.textContent ?? '').toContain('资产估算中，不影响导出结果。');
        expect(host.querySelector('#busy')?.textContent).toBe('false');
        if (variant === 'late obsolete estimate') {
          await act(async () => { host.querySelector<HTMLButtonElement>('#update-options')!.click(); });
        } else if (variant === 'closed receipt') {
          const again = Array.from(host.querySelectorAll('button')).find(b => b.textContent === '再生成一本')!;
          await act(async () => { again.click(); });
        }
        if (variant === 'late estimate failure') {
          await act(async () => failPlan('synthetic planner offline'));
          expect(host.querySelector('.abf-report')?.textContent ?? '').toContain('synthetic/fixture.epub');
          expect(host.querySelector('.abf-report')?.textContent ?? '').toContain('资产估算暂不可用');
          expect(host.querySelector('#error')?.textContent).toBe('');
          return;
        }
        await act(async () => finishPlan({
          tier: 'L1', notes: 'exact estimate fixture', total_cost_micros: 0,
          plans: [], allowed: 2, isolated: 25, isolated_ids: Array.from({ length: 25 }, (_, i) => 'candidate-' + i), museum: [], curated_count: 0,
        }));
        expect(host.textContent?.includes('exact estimate fixture')).toBe(variant === 'build finishes first');
        const isolation = host.querySelector('details[aria-label="隔离候选资产"]');
        if (variant === 'build finishes first') {
          expect(isolation?.querySelectorAll('li')).toHaveLength(20);
          expect(isolation?.textContent).toContain('candidate-19');
          expect(isolation?.textContent).not.toContain('candidate-20');
          expect(isolation?.textContent).toContain('不是导出文件里的资产清单');
        } else expect(isolation).toBeNull();
        expect(host.textContent).not.toContain('资产估算中，不影响导出结果。');
        return;
      }

      await act(async () => failPlan('synthetic planner offline'));
      const stayedBusy = host.querySelector('#busy')?.textContent;
      expect(host.querySelector('.abf-report')).toBeNull();

      await act(async () => {
        if (variant === 'superseded') host.querySelector<HTMLButtonElement>('#update-options')!.click();
        finishBuild(receipt);
      });

      const report = host.querySelector('.abf-report');
      if (variant === 'current') {
        expect(report?.textContent ?? '').toContain('synthetic/fixture.epub');
        expect(report?.textContent ?? '').toContain('synthetic/fixture.pdf');
        expect(report?.textContent ?? '').toContain('资产估算暂不可用');
      } else {
        expect(report).toBeNull();
        expect(host.textContent).not.toContain('资产估算暂不可用');
      }
      expect(stayedBusy).toBe('true');
      expect(host.querySelector('#busy')?.textContent).toBe('false');
      expect(host.querySelector('#error')?.textContent).toBe('');
    } finally {
      await act(() => root.unmount());
      vi.restoreAllMocks();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prev;
    }
  },
);

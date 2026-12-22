// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst, BuildOptions, BuildReportDto, PreflightReport } from '../types';

const draft: BookAst = { title: 'Studio build fixture', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };
const accepted: PreflightReport = { ready: true, summary: { errors: 0, warns: 0, ok: 1 }, checks: [] };
const blocked: PreflightReport = { ...accepted, summary: { errors: 1, warns: 0, ok: 0 }, checks: [
  { id: 'fixture', severity: 'error', label: 'Fixture blocker', detail: 'Fix the source first' },
] };
const receipt: BuildReportDto = { book_title: draft.title, epub: 'studio-fixture.epub', chapters: 0, blocks: 0, cache_hit: false,
  changed_chapters: 0, artworks: [], cost_tier: 'L1', estimated_cost_micros: 0, elapsed_ms: 1 };

async function mountStudio() {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  let finishCheck!: (value: PreflightReport) => void;
  let rejectCheck!: (err: Error) => void;
  let finishBuild!: (value: BuildReportDto) => void;
  let rejectBuild!: (err: unknown) => void;
  const check = vi.spyOn(api, 'preflight').mockImplementation(() => new Promise((resolve, reject) => {
    finishCheck = resolve;
    rejectCheck = reject;
  }));
  const build = vi.spyOn(api, 'buildFromAst').mockImplementation(() => new Promise((resolve, reject) => { finishBuild = resolve; rejectBuild = reject; }));
  const latest: { ast: BookAst | null; options: BuildOptions | null } = { ast: null, options: null };
  function Harness() {
    const { ast, options, error, report, loadAst, setOptions } = useStudio();
    latest.ast = ast;
    latest.options = options;
    return h('div', null,
      h('button', { id: 'load', onClick: () => loadAst(draft) }),
      h('button', { id: 'change-options', onClick: () => setOptions({ commercial: !options.commercial }) }),
      h(StudioMode),
      h('output', { id: 'error' }, error),
      h('output', { id: 'report' }, report?.epub));
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => { host.querySelector<HTMLButtonElement>('#load')!.click(); });
  } catch (e) {
    await act(() => root.unmount());
    vi.restoreAllMocks();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
    throw e;
  }
  return {
    host, check, build, latest,
    primary: () => host.querySelector<HTMLButtonElement>('.abf-studio-toolbar button.primary')!,
    finishCheck: (value: PreflightReport) => finishCheck(value),
    rejectCheck: (err: Error) => rejectCheck(err),
    finishBuild: (value: BuildReportDto) => finishBuild(value),
    rejectBuild: (err: unknown) => rejectBuild(err),
    async cleanup() {
      await act(() => root.unmount());
      vi.restoreAllMocks();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    },
  };
}

it('withholds Studio Mode EPUB export when preflight reports a blocking check', async () => {
  const studio = await mountStudio();
  try {
    await act(async () => { studio.primary().click(); });
    expect(studio.check).toHaveBeenCalledTimes(1);
    expect(studio.check.mock.calls[0][0]).toBe(studio.latest.ast);
    expect(studio.check.mock.calls[0][1]).toBe(studio.latest.options);
    expect(studio.build).not.toHaveBeenCalled();
    await act(async () => { studio.finishCheck({ ...blocked, ready: true, summary: { ...blocked.summary, warns: 1 }, checks: [...blocked.checks,
      { id: 'second', severity: 'warn', label: 'Second advisory', detail: 'Keep this visible too' },
    ] }); });
    const panel = studio.host.querySelector('.abf-preflight')!;
    expect(panel).not.toBeNull();
    expect(panel.querySelector('[role="status"]')?.classList.contains('error')).toBe(true);
    expect(panel.textContent).toContain('Fixture blocker');
    expect(panel.textContent).toContain('Second advisory');
    expect(studio.check).toHaveBeenCalledTimes(1);

    expect(studio.build).not.toHaveBeenCalled();
    expect(studio.host.querySelector('#report')?.textContent).toBe('');
    const error = studio.host.querySelector('#error')?.textContent ?? '';
    expect(error).toContain('Fixture blocker');
    expect(error).toContain('Fix the source first');
    expect(panel.textContent).toContain('整份当前书稿');
    await act(async () => { studio.host.querySelector<HTMLButtonElement>('#change-options')!.click(); });
    expect(panel.textContent).not.toContain('Second advisory');
  } finally {
    await studio.cleanup();
  }
});

it('shows a concrete encoding recovery path without exporting an invalid manuscript', async () => {
  const studio = await mountStudio();
  try {
    await act(async () => { studio.primary().click(); });
    await act(async () => { studio.finishCheck({ ...blocked, checks: [
      { id: 'encoding.replacement', severity: 'error', label: '编码完整性', detail: '发现 2 个替换字符（U+FFFD）。' },
    ] }); });
    expect(studio.build).not.toHaveBeenCalled();
    const error = studio.host.querySelector('#error')?.textContent ?? '';
    expect(error).toContain('编码完整性 — 发现 2 个替换字符（U+FFFD）。');
    expect(error).toContain('另存为 UTF-8');
    expect(error).toContain('重新导入');
  } finally {
    await studio.cleanup();
  }
});

it('builds Studio Mode EPUB once with the exact checked input after a ready preflight', async () => {
  const studio = await mountStudio();
  try {
    const direction = studio.host.querySelector<HTMLSelectElement>('[aria-label="EPUB 排版方向"]')!;
    expect(direction).not.toBeNull();
    await act(() => {
      direction.value = 'vertical';
      direction.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(studio.host.querySelector('.abf-frame-note')?.textContent).toContain('不验证导出');
    await act(async () => { studio.primary().click(); });
    expect(studio.check).toHaveBeenCalledTimes(1);
    expect(studio.check.mock.calls[0][1].vertical).toBe(true);
    expect(studio.check.mock.calls[0][0]).toBe(studio.latest.ast);
    expect(studio.check.mock.calls[0][1]).toBe(studio.latest.options);
    expect(studio.build).not.toHaveBeenCalled();
    await act(async () => { studio.finishCheck(accepted); });
    expect(studio.build).toHaveBeenCalledTimes(1);
    expect(studio.build.mock.calls[0][0]).toBe(studio.check.mock.calls[0][0]);
    expect(studio.build.mock.calls[0][1]).toBe(studio.check.mock.calls[0][1]);
    expect(studio.build.mock.calls[0][1].formats).toEqual(['epub']);
    await act(async () => { studio.finishBuild(receipt); });
    expect(studio.host.querySelector('.abf-studio-export-receipt')?.textContent).toContain('导出设置：竖排');
    expect(studio.host.querySelector('#report')?.textContent).toBe('studio-fixture.epub');
    expect(studio.host.querySelector('#error')?.textContent).toBe('');
  } finally {
    await studio.cleanup();
  }
});

it('rejects an export when settings change as an in-flight preflight completes', async () => {
  const studio = await mountStudio();
  try {
    const direction = studio.host.querySelector<HTMLSelectElement>('[aria-label="EPUB 排版方向"]')!;
    expect(direction).not.toBeNull();
    await act(async () => { studio.primary().click(); });
    expect(studio.check).toHaveBeenCalledTimes(1);
    expect(studio.build).not.toHaveBeenCalled();
    await act(async () => {
      direction.value = 'vertical';
      direction.dispatchEvent(new Event('change', { bubbles: true }));
      studio.finishCheck(accepted);
    });
    expect(studio.build).not.toHaveBeenCalled();
    expect(studio.host.querySelector('#report')?.textContent).toBe('');
    expect(studio.primary().disabled).toBe(false);
  } finally {
    await studio.cleanup();
  }
});

it('does not surface a stale manual preflight error after settings change', async () => {
  const studio = await mountStudio();
  try {
    await act(async () => { studio.host.querySelectorAll<HTMLButtonElement>('.abf-col.inspector [role="tab"]')[1].click(); });
    const checkButton = studio.host.querySelector<HTMLButtonElement>('.abf-preflight button')!;
    await act(async () => { checkButton.click(); });
    expect(studio.check).toHaveBeenCalledTimes(1);
    await act(async () => {
      studio.host.querySelector<HTMLButtonElement>('#change-options')!.click();
      studio.rejectCheck(new Error('late-settings-fixture'));
    });
    expect(studio.host.querySelector('#error')?.textContent).not.toContain('late-settings-fixture');
    expect(checkButton.disabled).toBe(false);
  } finally {
    await studio.cleanup();
  }
});

it.each([
  ['native string', ' 无法写入 EPUB 文件 ', '无法写入 EPUB 文件'],
  ['Error', new Error('EPUB exporter stopped'), 'EPUB exporter stopped'],
  ['arbitrary object', { message: 'PRIVATE_OBJECT_DETAIL' }, '请检查当前书稿和导出选项后重试'],
] as const)('shows the current Studio build failure for %s without a receipt', async (_label, reason, visible) => {
  const studio = await mountStudio();
  try {
    await act(async () => { studio.primary().click(); });
    await act(async () => { studio.finishCheck(accepted); });
    await act(async () => { studio.rejectBuild(reason); });
    expect(studio.host.querySelector('#report')?.textContent).toBe('');
    expect(studio.host.querySelector('#error')?.textContent).toBe('生成失败：' + visible + (typeof reason === 'object' && !(reason instanceof Error) ? '。' : ''));
    expect(studio.primary().disabled).toBe(false);
    expect(studio.host.querySelector('.abf-studio-export-receipt')).toBeNull();
  } finally {
    await studio.cleanup();
  }
});
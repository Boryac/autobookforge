// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { PreflightPanel } from '../components/Preflight';

const m = vi.hoisted(() => ({
  preflight: vi.fn(),
  context: { ast: {}, options: { formats: ['epub'] }, busy: false, setBusy: vi.fn(), setError: vi.fn(), captureStudioBuild: () => () => true },
}));
vi.mock('../ipc', () => ({ api: { preflight: m.preflight } }));
vi.mock('../state/store', () => ({ useStudio: () => m.context }));

const message = 'synthetic check detail';
const report = {
  ready: true,
  summary: { errors: 0, warns: 0, ok: 1 },
  checks: [{ id: 'synthetic', severity: 'ok', label: 'fixture', detail: message }],
};

async function withPanel(check: (host: HTMLDivElement, refresh: () => Promise<void>) => Promise<void>) {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  m.context.ast = {};
  m.context.options = { formats: ['epub'] };
  m.preflight.mockReset();
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const refresh = async () => { await act(async () => root.render(h(PreflightPanel))); };
  try {
    await refresh();
    await check(host, refresh);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
}

it('removes the previous preflight detail when export options change', () => withPanel(async (host, refresh) => {
  m.preflight.mockResolvedValueOnce(report);
  await act(async () => host.querySelector('button')!.click());
  expect(host.textContent).toContain(message);
  m.context.options = { formats: ['epub'] };
  await refresh();
  expect(host.textContent).not.toContain(message);
}));

it('does not show a late result for the preceding draft', () => withPanel(async (host, refresh) => {
  let complete!: (value: typeof report) => void;
  m.preflight.mockReturnValueOnce(new Promise<typeof report>(resolve => { complete = resolve; }));
  await act(async () => host.querySelector('button')!.click());
  m.context.ast = {};
  await refresh();
  await act(async () => complete(report));
  expect(host.textContent).not.toContain(message);
  const status = host.querySelector('[role="status"]');
  expect(status?.textContent).toContain('当前书稿或导出选项已变更，请重新运行出版前体检。');
  expect(status?.textContent).not.toContain('体检通过');
}));

it('announces each current outcome through the same live region without moving focus', () => withPanel(async host => {
  const live = host.querySelector('[role="status"]');
  const button = host.querySelector('button')!;
  expect(live).not.toBeNull();
  expect(live?.getAttribute('aria-atomic')).toBe('true');
  expect(live?.textContent).toBe('');
  button.focus();
  m.preflight.mockResolvedValueOnce(report);
  await act(async () => button.click());
  expect(host.querySelector('[role="status"]')).toBe(live);
  expect(live?.textContent).toBe('体检通过');
  expect(document.activeElement).toBe(button);
  m.preflight.mockResolvedValueOnce({ ...report, ready: false, summary: { errors: 1, warns: 0, ok: 0 } });
  await act(async () => button.click());
  expect(host.querySelector('[role="status"]')).toBe(live);
  expect(live?.textContent).toBe('存在阻断项');
  expect(document.activeElement).toBe(button);
}));

it('gives an external UTF-8 recovery step without changing returned evidence or unrelated suggestions', () => withPanel(async host => {
  const unavailableOption = '在导入时指定正确编码（UTF-8 / GB18030 / BIG5）后重新摄取。';
  const nativeDiagnostic = '发现 2 个替换字符（U+FFFD），疑似编码识别错误。';
  const nativeReport = {
    ...report,
    ready: false,
    summary: { errors: 1, warns: 1, ok: 0 },
    checks: [
      { id: 'encoding.replacement', severity: 'error', label: '编码完整性', detail: nativeDiagnostic, fix: unavailableOption },
      { id: 'structure.empty_chapters', severity: 'warn', label: '空章节', detail: '一章为空', fix: '删除空章或补充其正文。' },
    ],
  };
  m.preflight.mockResolvedValueOnce(nativeReport);
  await act(async () => host.querySelector('button')!.click());
  expect(host.textContent).toContain(nativeDiagnostic);
  expect(host.textContent).toContain('另存为 UTF-8');
  expect(host.textContent).toContain('重新导入');
  expect(host.textContent).toContain('不会自动修改源稿');
  expect(host.textContent).not.toContain(unavailableOption);
  expect(host.textContent).toContain('删除空章或补充其正文。');
  expect(nativeReport.checks[0].fix).toBe(unavailableOption);
}));

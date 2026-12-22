// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, expect, it, vi } from 'vitest';
import { StudioNativeNavigationReview } from '../components/StudioNativeNavigationReview';
import { api } from '../publishing/ipc';
import type { WorkbenchPreview } from '../publishing/core/workbenchEditorial';

vi.mock('../publishing/ipc', () => ({
  isTauri: vi.fn(),
  api: { workbenchPreview: vi.fn(), workbenchApproveSelected: vi.fn(), workbenchRollbackLast: vi.fn() },
}));
import { isTauri } from '../publishing/ipc';

const row = '上一章 | 目录 | 下一章\r\n';
const text = '\uFEFF' + row + '正文\r\n' + row;
const size = (value: string) => new TextEncoder().encode(value).length;
const scope = { start: 0, end: size(text) };
const makePreview = (): WorkbenchPreview => ({
  scope, preview_id: 1, revision: 1024, truncated: false,
  patches: [
    { id: 1, span: { start: 3, end: 3 + size(row) }, original: row, replacement: null, kind: 'Strip', level: 'L1', reason: 'nav-exact', confidence: 1, status: 'Proposed' },
    { id: 3, span: { start: size(text) - size(row), end: size(text) }, original: row, replacement: null, kind: 'Strip', level: 'L1', reason: 'nav-exact', confidence: 1, status: 'Proposed' },
  ],
});

(globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
let root: ReturnType<typeof createRoot> | undefined;
let host: HTMLDivElement;
async function render(profile: 'conservative' | 'deep' | 'standard' = 'conservative', key = 'first') {
  if (!root) { host = document.body.appendChild(document.createElement('div')); root = createRoot(host); }
  const view = createElement(StudioNativeNavigationReview, { key, source: text, profile, customRules: [], protection: ['正文'] });
  await act(async () => root!.render(view));
}
async function click(name: string) {
  const control = host.querySelector<HTMLInputElement | HTMLButtonElement>('[name="' + name + '"]');
  expect(control).not.toBeNull();
  await act(async () => control!.click());
}
afterEach(async () => {
  if (root) { await act(async () => root!.unmount()); host.remove(); root = undefined; }
  vi.resetAllMocks();
});

it('holds on web and unsupported native modes instead of using browser fallback', async () => {
  vi.mocked(isTauri).mockReturnValue(false);
  await render();
  expect(host.querySelector('[name="native-navigation-preview"]')).toBeNull();
  vi.mocked(isTauri).mockReturnValue(true);
  await render('deep');
  expect(host.querySelector('[name="native-navigation-preview"]')).toBeNull();
  expect(api.workbenchPreview).not.toHaveBeenCalled();
});

it('uses raw bytes, applies only the checked ID and reviews exact rollback in memory', async () => {
  vi.mocked(isTauri).mockReturnValue(true);
  vi.mocked(api.workbenchPreview).mockResolvedValue(makePreview());
  const modified = '\uFEFF正文\r\n' + row;
  vi.mocked(api.workbenchApproveSelected).mockResolvedValue({ state: 'applied', revision: 1025, effective_text: modified, rollback_available: true });
  vi.mocked(api.workbenchRollbackLast).mockResolvedValue({ state: 'rolled_back', revision: 1026, effective_text: text, rollback_available: false });
  await render();
  await click('native-navigation-preview');
  const [req] = vi.mocked(api.workbenchPreview).mock.calls[0];
  expect(req).toMatchObject({ source: text, scope, settings: { mode: { kind: 'conservative' }, protection: ['正文'] } });
  await click('native-navigation-patch-1');
  await click('native-navigation-apply');
  expect(api.workbenchApproveSelected).toHaveBeenCalledWith({ ...req, current_revision: 1024, preview_id: 1, patch_ids: [1] });
  expect(host.querySelector<HTMLTextAreaElement>('[name="native-navigation-result"]')?.value).toBe(modified.replaceAll('\r\n', '\n'));
  await click('native-navigation-rollback');
  expect(api.workbenchRollbackLast).toHaveBeenCalledWith({ draft_id: req.draft_id, source: text, scope, current_revision: 1025 });
  expect(host.querySelector<HTMLTextAreaElement>('[name="native-navigation-result"]')?.value).toBe(text.replaceAll('\r\n', '\n'));
});

it('ignores a response for closed settings and refuses a malformed strip range', async () => {
  vi.mocked(isTauri).mockReturnValue(true);
  let resolve!: (offer: WorkbenchPreview) => void;
  vi.mocked(api.workbenchPreview).mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  await render();
  await click('native-navigation-preview');
  await render('standard', 'second');
  await act(async () => resolve(makePreview()));
  expect(host.querySelector('[name="native-navigation-patch-1"]')).toBeNull();
  const bad = makePreview();
  bad.patches[0].span.start = 0;
  bad.patches[0].original = '\uFEFF' + row;
  vi.mocked(api.workbenchPreview).mockResolvedValueOnce(bad);
  await click('native-navigation-preview');
  expect(host.querySelector('[name="native-navigation-patch-1"]')).toBeNull();
  expect(api.workbenchApproveSelected).not.toHaveBeenCalled();
});

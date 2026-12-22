// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core';
import { afterEach, expect, it, vi } from 'vitest';
import { api } from '../ipc';
import type { WorkbenchApprovalRequest, WorkbenchPreviewRequest, WorkbenchRollbackRequest } from './workbenchEditorial';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const source = '\uFEFF上一章 | 目录 | 下一章\r\n正文\r\n';
const scope = { start: 0, end: new TextEncoder().encode(source).length };
const draft_id = 'draft-1';
const preview: WorkbenchPreviewRequest = {
  draft_id, source, scope,
  settings: { mode: { kind: 'custom', rule_ids: ['nav-expanded', 'nav-exact'] }, protection: ['正文', '序言'] },
};
const approve: WorkbenchApprovalRequest = { ...preview, current_revision: 2048, preview_id: 7, patch_ids: [3] };
const rollback: WorkbenchRollbackRequest = { draft_id, source, scope, current_revision: 2049 };

afterEach(() => {
  Reflect.deleteProperty(window, '__TAURI_INTERNALS__');
  vi.resetAllMocks();
});

it('sends exact Workbench requests only to the dedicated desktop commands', async () => {
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  const call = vi.mocked(invoke);
  const offer = { preview_id: 7, revision: 2048, scope, patches: [], truncated: false };
  const applied = { state: 'applied', revision: 2049, effective_text: '\uFEFF正文\r\n', rollback_available: true };
  const rolledBack = { state: 'rolled_back', revision: 2050, effective_text: source, rollback_available: false };
  call.mockResolvedValueOnce(offer).mockResolvedValueOnce(applied).mockResolvedValueOnce(rolledBack);
  await expect(api.workbenchPreview(preview)).resolves.toBe(offer);
  await expect(api.workbenchApproveSelected(approve)).resolves.toBe(applied);
  await expect(api.workbenchRollbackLast(rollback)).resolves.toBe(rolledBack);
  expect(call.mock.calls).toEqual([
    ['studio_workbench_preview', { request: preview }],
    ['studio_workbench_approve_selected', { request: approve }],
    ['studio_workbench_rollback_last', { request: rollback }],
  ]);
});

it('does not fall back to a browser preview, apply or rollback', async () => {
  await expect(api.workbenchPreview(preview)).rejects.toThrow(/desktop Studio/);
  await expect(api.workbenchApproveSelected(approve)).rejects.toThrow(/desktop Studio/);
  await expect(api.workbenchRollbackLast(rollback)).rejects.toThrow(/desktop Studio/);
  expect(invoke).not.toHaveBeenCalled();
});

// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditorialProposalPanel } from '../components/views/EditorialProposalPanel';
import {
  clipEditorialExcerpt, editorialScopeContext, getEditorialPreviewRequest, validatedEditorialPreview,
  type EditorialActionResult, type EditorialApprovalRequest, type EditorialDraft,
  type EditorialPreview, type EditorialPreviewRequest, type EditorialRollbackRequest,
} from './editorialProposal';

const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
let element: HTMLDivElement;
let root: Root;

const draft: EditorialDraft = { id: 'chapter-1', title: 'Chapter 1', text: '甲迫不急待。。' };
function samplePreview(request: EditorialPreviewRequest): EditorialPreview {
  return {
    preview_id: 3, revision: 4, scope: request.scope, truncated: false, patches: [
      { id: 4, span: { start: 18, end: 21 }, original: '。', replacement: null,
        kind: 'Strip', level: 'L2', reason: 'Repeated punctuation', confidence: 1, status: 'Proposed' },
      { id: 7, span: { start: 3, end: 15 }, original: '迫不急待', replacement: '迫不及待',
        kind: 'Review', level: 'L2', reason: 'Idiom correction', confidence: 0.99, status: 'Proposed' },
    ],
  };
}

beforeEach(() => {
  env.IS_REACT_ACT_ENVIRONMENT = true;
  element = document.createElement('div');
  document.body.append(element);
  root = createRoot(element);
});

afterEach(async () => {
  await act(() => root.unmount());
  element.remove();
  env.IS_REACT_ACT_ENVIRONMENT = false;
});

function findButton(prefix: string) {
  return Array.from(element.querySelectorAll('button')).find((button) => button.textContent?.startsWith(prefix));
}

async function click(prefix: string) {
  const button = findButton(prefix);
  expect(button).toBeDefined();
  await act(async () => { button?.click(); });
}

describe('EditorialProposalPanel', () => {
  it('requires explicit selected IDs and a human apply button, then offers dry rollback', async () => {
    const preview = vi.fn(async (request: EditorialPreviewRequest) => samplePreview(request));
    const approve = vi.fn(async (_request: EditorialApprovalRequest): Promise<EditorialActionResult> => ({
      state: 'applied', rollback_available: true, revision: 5, effective_text: '甲迫不及待。。',
    }));
    const rollback = vi.fn(async (_request: EditorialRollbackRequest): Promise<EditorialActionResult> => ({
      state: 'rolled_back', rollback_available: false, revision: 6, effective_text: draft.text,
    }));
    await act(() => root.render(createElement(EditorialProposalPanel, {
      draft, preview, approveSelection: approve, rollbackLast: rollback, locale: 'en',
    })));
    expect(preview).not.toHaveBeenCalled();
    await click('Create local proposals');
    expect(preview.mock.calls[0][0]).toEqual({ draft_id: draft.id, source: draft.text, scope: { start: 0, end: 21 } });
    expect(approve).not.toHaveBeenCalled();
    expect(findButton('Apply selected')?.disabled).toBe(true);
    const picks = element.querySelectorAll<HTMLInputElement>('input[type="checkbox"]');
    expect(picks.length).toBe(2);
    // Picks are source-ordered rather than incoming response order.
    await act(() => picks[0].click());
    expect(approve).not.toHaveBeenCalled();
    await click('Apply selected');
    expect(approve.mock.calls[0][0]).toEqual({
      draft_id: draft.id, source: draft.text, preview_id: 3, current_revision: 4, patch_ids: [7],
    });
    expect(findButton('Apply selected')).toBeUndefined();
    expect(element.querySelector('section[aria-label="In-memory preview result"] pre')?.textContent).toBe('甲迫不及待。。');
    expect(rollback).not.toHaveBeenCalled();
    await click('Undo last');
    expect(rollback.mock.calls[0][0]).toEqual({ draft_id: draft.id, current_revision: 5, source: draft.text });
    expect(element.querySelector('section[aria-label="In-memory preview result"] pre')?.textContent).toBe(draft.text);
  });

  it('refuses a changed draft and rejects proposals with inconsistent UTF-8 anchors', async () => {
    const approve = vi.fn(async (_request: EditorialApprovalRequest): Promise<EditorialActionResult> => ({
      state: 'unavailable', message: 'No host',
    }));
    const preview = vi.fn(async (request: EditorialPreviewRequest) => samplePreview(request));
    const view = (input: EditorialDraft) => createElement(EditorialProposalPanel, {
      draft: input, preview, approveSelection: approve, locale: 'en',
    });
    await act(() => root.render(view(draft)));
    await click('Create local proposals');
    await act(() => root.render(view({ ...draft, id: 'different-section' })));
    expect(element.querySelector('[role="alert"]')?.textContent).toContain('has changed');
    expect(findButton('Apply selected')).toBeUndefined();
    expect(approve).not.toHaveBeenCalled();
    const request = getEditorialPreviewRequest(draft);
    const invalid = samplePreview(request);
    invalid.patches[0].span.start = 19; // inside a Chinese UTF-8 code point
    expect(() => validatedEditorialPreview(invalid, request)).toThrow();
    await act(() => root.render(view({ ...draft, scope: { start: 1, end: 20 } })));
    await click('Create local proposals');
    expect(preview).toHaveBeenCalledTimes(1);
    expect(element.querySelector('[role="alert"]')?.textContent).toContain('valid UTF‑8');
  });

  it('consumes local authorization even when the native session reports a stale preview', async () => {
    const preview = vi.fn(async (request: EditorialPreviewRequest) => samplePreview(request));
    const approve = vi.fn(async (_request: EditorialApprovalRequest): Promise<EditorialActionResult> => ({
      state: 'stale', message: 'Source changed in the host',
    }));
    await act(() => root.render(createElement(EditorialProposalPanel, { draft, preview, approveSelection: approve, locale: 'en' })));
    await click('Create local proposals');
    await act(() => element.querySelector<HTMLInputElement>('input[type="checkbox"]')?.click());
    await click('Apply selected');
    expect(approve).toHaveBeenCalledTimes(1);
    expect(element.querySelector('[role="alert"]')?.textContent).toContain('Refresh proposals');
    expect(findButton('Apply selected')).toBeUndefined();
    expect(element.querySelector('section[aria-label="In-memory preview result"]')).toBeNull();
  });
});


it('shows the exact late UTF-8 section before, after, and after explicit rollback without changing the source', async () => {
  const prefix = '\u{1F301}\u524d\u8a00\u3002'.repeat(9000) + '\n\n';
  const before = '\u6668\u96fe\u91cc\uff0c\u7ad9\u724c\u4eae\u4e86\u3002\u3002\u3002';
  const after = '\u6668\u96fe\u91cc\uff0c\u7ad9\u724c\u4eae\u4e86\u3002';
  const suffix = '\n\n\u540e\u8bb0\u539f\u6837\u3002';
  const measure = (value: string) => new TextEncoder().encode(value).length;
  const source = prefix + before + suffix;
  const scope = { start: measure(prefix), end: measure(prefix + before) };
  const late = { id: 'late', text: source, scope };
  const preview = vi.fn(async (request: EditorialPreviewRequest): Promise<EditorialPreview> => ({
    preview_id: 3, revision: 4, scope: request.scope, truncated: false,
    patches: [{ id: 7, span: { start: scope.end - 6, end: scope.end }, original: '\u3002\u3002', replacement: null,
      kind: 'Strip', level: 'L2', reason: 'Repeated punctuation', confidence: 1, status: 'Proposed' }],
  }));
  let effective = prefix + after + suffix;
  const approve = vi.fn(async (_request: EditorialApprovalRequest): Promise<EditorialActionResult> => ({
    state: 'applied', rollback_available: true, revision: 5, effective_text: effective,
  }));
  const rollback = vi.fn(async (_request: EditorialRollbackRequest): Promise<EditorialActionResult> => ({
    state: 'rolled_back', rollback_available: false, revision: 6, effective_text: source,
  }));
  const render = (input: EditorialDraft) => act(() => root.render(createElement(EditorialProposalPanel, {
    draft: input, preview, approveSelection: approve, rollbackLast: rollback, locale: 'en',
  })));
  const shownResult = () => element.querySelector('section[aria-label="In-memory preview result"] pre');
  await render(late);
  await click('Create local proposals');
  expect(element.querySelector('[aria-label="Selected source context"] pre')?.textContent).toBe(before);
  expect(approve).not.toHaveBeenCalled();
  await act(() => element.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click());
  await click('Apply selected');
  expect(approve.mock.calls[0][0]).toMatchObject({ draft_id: late.id, source, patch_ids: [7] });
  expect(shownResult()?.textContent).toBe(after);
  await click('Undo last');
  expect(rollback.mock.calls[0][0]).toEqual({ draft_id: late.id, current_revision: 5, source });
  expect(shownResult()?.textContent).toBe(before);
  expect(late.text).toBe(source);

  effective = 'foreign prefix' + after + suffix;
  await click('Create local proposals');
  await act(() => element.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click());
  await click('Apply selected');
  expect(shownResult()).toBeNull();
  expect(findButton('Undo last')).toBeUndefined();
  expect(element.querySelector('[role="alert"]')?.textContent).toContain('exact section');
  await render({ ...late, id: 'other' });
  expect(shownResult()).toBeNull();
});


it('rejects split and ambiguous exterior boundaries, represents deletion, and clips without splitting an astral character', () => {
  const prefix = '\uFEFF\u96EA';
  const source = prefix + 'word' + prefix;
  const scope = { start: 6, end: 10 };
  const request = { draft_id: 'scope', source, scope };
  expect(editorialScopeContext(request)).toBe('word');
  expect(editorialScopeContext(request, prefix + prefix)).toBe('');
  expect(editorialScopeContext(request, prefix)).toBeNull();
  expect(editorialScopeContext({ ...request, scope: { ...scope, start: 5 } })).toBeNull();
  const clipped = clipEditorialExcerpt('a'.repeat(31_999) + '\u{1F301}b');
  expect(clipped).toEqual({ text: 'a'.repeat(31_999), clipped: true });
});

it('uses the native undo witness for two separate user presses and never replays a stale result', async () => {
  const firstApplied = '甲迫不及待。。';
  const secondApplied = '甲迫不及待。';
  const preview = vi.fn()
    .mockImplementationOnce(async (r: EditorialPreviewRequest) => samplePreview(r))
    .mockImplementationOnce(async (r: EditorialPreviewRequest) => ({
      ...samplePreview(r), preview_id: 8, revision: 5, patches: [samplePreview(r).patches[0]],
    }));
  const approve = vi.fn<(_r: EditorialApprovalRequest) => Promise<EditorialActionResult>>()
    .mockResolvedValueOnce({ state: 'applied', revision: 5, effective_text: firstApplied, rollback_available: true })
    .mockResolvedValueOnce({ state: 'applied', revision: 6, effective_text: secondApplied, rollback_available: true });
  const rollback = vi.fn<(_r: EditorialRollbackRequest) => Promise<EditorialActionResult>>()
    .mockResolvedValueOnce({ state: 'rolled_back', revision: 7, effective_text: firstApplied, rollback_available: true })
    .mockResolvedValueOnce({ state: 'rolled_back', revision: 8, effective_text: draft.text, rollback_available: false });
  await act(() => root.render(createElement(EditorialProposalPanel, {
    draft, preview, approveSelection: approve, rollbackLast: rollback, locale: 'en',
  })));
  const displayed = () => element.querySelector('section[aria-label="In-memory preview result"] pre')?.textContent;
  for (const [id, text] of [[7, firstApplied], [4, secondApplied]] as const) {
    await click('Create local proposals');
    await act(() => element.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click());
    await click('Apply selected');
    expect(approve.mock.lastCall?.[0].patch_ids).toEqual([id]);
    expect(displayed()).toBe(text);
  }
  await click('Undo last');
  expect(rollback.mock.calls).toEqual([[{ draft_id: draft.id, current_revision: 6, source: draft.text }]]);
  expect(displayed()).toBe(firstApplied);
  await click('Undo last');
  expect(rollback.mock.calls[1][0]).toEqual({ draft_id: draft.id, current_revision: 7, source: draft.text });
  expect(displayed()).toBe(draft.text);
  expect(findButton('Undo last')).toBeUndefined();
  expect(rollback).toHaveBeenCalledTimes(2);
});

it('withholds the next undo when the native rollback returns the wrong revision', async () => {
  const preview = vi.fn(async (r: EditorialPreviewRequest) => samplePreview(r));
  const approve = vi.fn(async (): Promise<EditorialActionResult> => ({
    state: 'applied', revision: 5, effective_text: '甲迫不及待。。', rollback_available: true,
  }));
  const rollback = vi.fn(async (): Promise<EditorialActionResult> => ({
    state: 'rolled_back', revision: 5, effective_text: draft.text, rollback_available: true,
  }));
  await act(() => root.render(createElement(EditorialProposalPanel, {
    draft, preview, approveSelection: approve, rollbackLast: rollback, locale: 'en',
  })));
  await click('Create local proposals');
  await act(() => element.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click());
  await click('Apply selected');
  await click('Undo last');
  expect(element.querySelector('section[aria-label="In-memory preview result"]')).toBeNull();
  expect(findButton('Undo last')).toBeUndefined();
  expect(rollback).toHaveBeenCalledTimes(1);
});


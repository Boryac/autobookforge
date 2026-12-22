// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { LocalPublisherReview } from '../components/views/LocalPublisherReview';
import { comparePublisherReceipts } from './localPublisherReview';

const tuple = { edition_id: 'proof-1', blake3: 'a'.repeat(64), bytes: 152 };
const handoff = { schema_version: 1, project_id: 'alpha-p', record_only: true, publication_approved: false, ...tuple };
const next = { schema_version: 1, project_id: 'alpha-p', actor_id: 'reviewer', record_only: true, role: 'editor',
  stage: 'editorial_review', expected_revision: 1, handoff_requirement: 'match_active_package', prior_handoff: tuple,
  actions: [{ action: 'approve_editorial', requires_reason: false }, { action: 'request_revision', requires_reason: true }] };
const inspect = (n: unknown, p: unknown) => comparePublisherReceipts(JSON.stringify(n), JSON.stringify(p));

it('holds cross-project equal digests, tuple changes, closed and invalid roles; explains new and revised candidates', () => {
  expect(inspect(next, { ...handoff, project_id: 'beta-p' })).toMatchObject({ reason: 'project' });
  for (const patch of [{ bytes: 151 }, { edition_id: 'proof-2' }, { blake3: 'b'.repeat(64) }]) {
    expect(inspect(next, { ...handoff, ...patch })).toMatchObject({ reason: 'mismatch' });
  }
  expect(inspect({ ...next, role: 'admin' }, handoff)).toMatchObject({ reason: 'invalid' });
  expect(inspect({ ...next, stage: 'distribution_approved', actions: [], handoff_requirement: 'stage_closed' }, handoff)).toMatchObject({ reason: 'closed' });
  const draft = { ...next, stage: 'draft', role: 'author', actions: [{ action: 'submit_draft', requires_reason: false }] };
  expect(inspect({ ...draft, prior_handoff: null, handoff_requirement: 'optional_new_handoff' }, handoff)).toMatchObject({ status: 'optional_new_handoff' });
  expect(inspect({ ...draft, handoff_requirement: 'submit_revised_package' }, handoff)).toMatchObject({ reason: 'same_revision' });
  expect(inspect({ ...draft, handoff_requirement: 'submit_revised_package' }, { ...handoff, blake3: 'b'.repeat(64) })).toMatchObject({ status: 'submit_revised_package' });
});

it('requires explicit comparison and immediately hides a result when either receipt changes', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const type = (index: number, value: unknown) => act(() => {
    const input = host.querySelectorAll('textarea')[index];
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(input, JSON.stringify(value));
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  try {
    await act(() => root.render(<LocalPublisherReview />));
    await type(0, next);
    await type(1, handoff);
    expect(host.querySelector('[role="status"]')).toBeNull();
    await act(() => host.querySelector('button')!.click());
    expect(host.querySelector('[role="status"]')?.textContent).toContain('reviewer (editor)');
    expect(host.textContent).toContain('reason required');
    expect(host.textContent).toContain('cannot verify identity, freshness, actual bytes, or approval');
    await type(1, { ...handoff, project_id: 'beta-p' });
    expect(host.querySelector('[role="status"]')).toBeNull();
    await act(() => host.querySelector('button')!.click());
    expect(host.querySelector('[role="alert"]')?.textContent).toContain('different projects');
  } finally {
    await act(() => root.unmount());
    scope.IS_REACT_ACT_ENVIRONMENT = false;
    host.remove();
  }
});

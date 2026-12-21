// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { QualityDossierPanel } from '../components/views/QualityDossierPanel';
import { parseQualityBundle, type ManualFixtureReview, type QualityDossier, type QualityReviewInput } from './qualityDossier';

const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
let element: HTMLDivElement;
let root: Root;

const subject = { kind: 'template' as const, item_id: 'layout-1', item_revision: 'v3',
  sample_id: 'sample-1', sample_revision: 'r4' };

function records(): ManualFixtureReview[] {
  return [
    { subject, criterion: 'reading_order', reviewer: 'Editor A', record_id: 'manual-a', outcome: 'pass', notes: 'Followed headings.' },
    { subject, criterion: 'reading_order', reviewer: 'Editor B', record_id: 'manual-b', outcome: 'fail', notes: 'Footnote return failed.' },
    { subject: { ...subject, sample_revision: 'older' }, criterion: 'reading_order', reviewer: 'Editor C', record_id: 'old-review', outcome: 'pass', notes: 'Previous sample.' },
    { subject, criterion: 'image_alternatives', reviewer: 'SUBMITTER', record_id: 'self-check', outcome: 'pass', notes: 'Same person.' },
  ];
}

function input(): QualityReviewInput {
  return { subject, submitted_by: 'Submitter', manual_reviews: records(),
    reader_targets: [{ reader_id: 'kobo', version: 'test-version', platform: 'Linux test emulator', workflow: 'native_epub' }],
    required_features: ['ruby'],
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

async function button(label: string) {
  const target = Array.from(element.querySelectorAll('button')).find((node) => node.textContent === label);
  expect(target).toBeDefined();
  await act(async () => { target?.click(); });
}

async function setJson(raw: string) {
  const input = element.querySelector('textarea')!;
  const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')?.set;
  await act(() => {
    setter?.call(input, raw);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
}

describe('QualityDossierPanel', () => {
  it('loads a local bundle, keeps conflicting exact-revision reviews together, and displays the authoritative block', async () => {
    const report: QualityDossier = {
      schema_version: 1, subject, readiness: 'needs_remediation', scope: 'Internal only',
      criteria: [{
        status: 'failed', code: 'compatibility.ruby', detail: 'Ruby clipping on narrow pages',
        record_id: 'fixture-report', target: input().reader_targets![0],
        location: { doc: 'sample-1', node: 'c3:9', span: { start: 40, end: 57 } },
      }],
    };
    const evaluate = vi.fn(async (_request: QualityReviewInput) => report);
    await act(() => root.render(createElement(QualityDossierPanel, { evaluate, locale: 'en' })));
    await setJson(JSON.stringify(input()));
    await button('Load evidence');
    expect(element.textContent).toContain('Editor A');
    expect(element.textContent).toContain('Editor B');
    const reviewFields = element.querySelectorAll('fieldset')[1];
    expect(reviewFields.textContent).not.toContain('Editor C');
    expect(reviewFields.textContent).toContain('Excluded records for other candidates or revisions: 1');
    const checks = element.querySelectorAll<HTMLInputElement>('input[type="checkbox"]');
    expect(checks[1].disabled).toBe(true);
    await act(() => checks[0].click());
    await button('Evaluate internal review readiness');
    const request = evaluate.mock.calls[0][0];
    expect(request.manual_reviews?.map((record) => record.record_id)).toEqual(['manual-a', 'manual-b']);
    expect(request.required_features).toEqual(['ruby']);
    expect(element.textContent).toContain('Remediation needed');
    expect(element.textContent).toContain('kobo · test-version · Linux test emulator · native_epub');
    expect(element.textContent).toContain('sample-1 · c3:9 · [40, 57) UTF-8 bytes');
    expect(element.textContent).toContain('No certification, badge, or compliance finding is issued.');
  });

  it('reports a bridge failure without inventing product readiness', async () => {
    const evaluate = vi.fn(async (_request: QualityReviewInput): Promise<QualityDossier> => {
      throw new Error('Desktop evaluator offline');
    });
    await act(() => root.render(createElement(QualityDossierPanel, { evaluate, initialInput: input(), locale: 'en' })));
    await button('Evaluate internal review readiness');
    expect(evaluate.mock.calls[0][0].manual_reviews).toEqual([]);
    expect(element.querySelector('[role=alert]')?.textContent).toContain('Desktop evaluator offline');
    expect(element.querySelector('section[aria-label="Evidence results"]')).toBeNull();
  });

  it('rejects malformed input and does not render results bound to another subject', async () => {
    expect(() => parseQualityBundle(JSON.stringify({ ...input(), reader_targets: [] as unknown as string, accidental: true }))).toThrow();
    const evaluate = vi.fn(async (_request: QualityReviewInput): Promise<QualityDossier> => ({
      schema_version: 1, subject: { ...subject, item_revision: 'different' },
      readiness: 'ready_for_internal_review', criteria: [], scope: 'Internal only',
    }));
    await act(() => root.render(createElement(QualityDossierPanel, { evaluate, initialInput: input(), locale: 'en' })));
    await button('Evaluate internal review readiness');
    expect(element.querySelector('[role=alert]')?.textContent).toContain('unexpected schema or subject');
    expect(element.textContent).not.toContain('Ready for internal review');
  });
});

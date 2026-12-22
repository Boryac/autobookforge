// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioProductionCleanerReview } from '../components/StudioProductionCleanerReview';
import { buildCleanerApprovalHandoff, cleanerProductionPreviewCommand, verifyProductionCleaner } from './studioProductionCleaner';

const encode = (value: string) => new TextEncoder().encode(value).buffer;
const digest = (bytes: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const original = { name: 'book.txt', text: '\ufeff开场😀\r\n广告\r\n末尾。', sha: digest(encode('\ufeff开场😀\r\n广告\r\n末尾。')) };
const actualDraft = '开场😀\n末尾。';
const options = { remove_ads: true, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false };
const report = {
  kind: 'cleaner-fidelity-review-v1', source_sha256: original.sha, source_basename_sha256: digest(encode(original.name)),
  draft_utf8_sha256: digest(encode(actualDraft)), source_basis: 'utf8_input_after_optional_bom', offset_unit: 'unicode_code_point',
  truncated: false, changed_span_count: 1, options,
  disposition: 'human_review_required_no_source_changes_or_approved_deletions',
  line_tallies: { equal_source_lines: 2, source_lines_in_changed_spans: 1, draft_lines_in_changed_spans: 0 },
  changed_spans: [{ alignment: 'delete', source: { first_line: 2, end_line_exclusive: 3, start: 5, end: 7 },
    draft: { first_line: 2, end_line_exclusive: 2, start: 4, end: 4 } }],
};
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });

it('requires exact hashes, source basename, full reliable offsets and truly unchanged gaps', async () => {
  stub();
  try {
    const pair = await verifyProductionCleaner(original, encode(JSON.stringify(report)), encode(actualDraft));
    expect(pair).toMatchObject({ lineEndingsChanged: true, regions: [{ before: '广告', after: '', sourceFirst: 2, sourceStop: 3 }] });
    expect(JSON.parse(buildCleanerApprovalHandoff(original, 'fidelity.json', pair!)!.decision)).toEqual({
      schema: 'autobookforge.cleaner-draft-decision.v1', decision: 'accept',
      source_sha256: original.sha, report_sha256: digest(encode(JSON.stringify(report))), draft_utf8_sha256: report.draft_utf8_sha256,
    });
    expect(cleanerProductionPreviewCommand(original, options)).toContain(" --profile with-ad-rules --source-sha256 " + original.sha +
      " --draft-preview './abf-cleaner-candidate.txt'");
    expect(cleanerProductionPreviewCommand({ ...original, name: '../other.txt' }, options)).toBeNull();
    for (const changed of [
      { ...report, truncated: true },
      { ...report, source_sha256: 'a'.repeat(64) },
      { ...report, changed_spans: [{ ...report.changed_spans[0], source: { ...report.changed_spans[0].source, start: 6 } }] },
      { ...report, changed_span_count: 2, changed_spans: [report.changed_spans[0], report.changed_spans[0]] },
    ]) expect(await verifyProductionCleaner(original, encode(JSON.stringify(changed)), encode(actualDraft))).toBeNull();
    expect(await verifyProductionCleaner({ ...original, name: 'other.txt' }, encode(JSON.stringify(report)), encode(actualDraft))).toBeNull();
    expect(await verifyProductionCleaner(original, encode(JSON.stringify(report)), encode(actualDraft + '\n'))).toBeNull();
    const hidden = actualDraft.replace('末尾', '暗改');
    expect(await verifyProductionCleaner(original, encode(JSON.stringify({ ...report, draft_utf8_sha256: digest(encode(hidden)) })),
      encode(hidden))).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('checks separate actual files and only exposes approval after every region and full candidate consent', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]');
  const button = (label: string) => Array.from(host.querySelectorAll('button')).find(node => node.textContent === label)!;
  async function choose(name: string, fileName: string, value: string) {
    const file = get<HTMLInputElement>(name)!;
    const bytes = encode(value);
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: fileName, size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => file.dispatchEvent(new Event('change', { bubbles: true })));
  }
  try {
    await act(async () => root.render(createElement(StudioProductionCleanerReview, { original })));
    await act(async () => button('审阅 Python 清洗候选').click());
    await choose('production-cleaner-report-file', 'abf-cleaner-fidelity.json', JSON.stringify(report));
    expect(button('核验原稿、报告与候选').disabled).toBe(true);
    await choose('production-cleaner-draft-file', 'candidate.txt', actualDraft);
    await act(async () => button('核验原稿、报告与候选').click());
    expect(get<HTMLTextAreaElement>('production-cleaner-full-draft')?.value).toBe(actualDraft);
    expect(get('production-cleaner-accept')).toBeNull();
    await act(async () => button('标记此区间已核对').click());
    expect(get('production-cleaner-approve-command')).toBeNull();
    await act(async () => get('production-cleaner-accept')!.click());
    expect(get<HTMLTextAreaElement>('production-cleaner-approve-command')?.value).toContain('tools/approve_cleaner_draft.py');
    await act(async () => button('暂不接受此区间').click());
    expect(get('production-cleaner-approve-command')).toBeNull();
    await choose('production-cleaner-draft-file', 'candidate.txt', actualDraft + '\n');
    await act(async () => button('核验原稿、报告与候选').click());
    expect(host.querySelector('[role=status]')?.textContent).toContain('核对未通过');
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});

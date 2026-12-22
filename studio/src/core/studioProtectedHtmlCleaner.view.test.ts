// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioProtectedHtmlCleaner } from '../components/StudioProtectedHtmlCleaner';
import { buildProtectedHtmlApprovalHandoff, buildProtectedHtmlReviewCommand, buildRawHtmlProjectionCommand,
  readHtmlCleanerFile, verifyHtmlProjection, verifyProtectedHtmlReview } from './studioProtectedHtmlCleaner';

const encode = (value: string) => new TextEncoder().encode(value).buffer;
const hash = (bytes: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const htmlRaw = encode('<html><script>not-a-dom-node</script><pre>  code😀  \r\nnext</pre></html>');
const txtRaw = encode('Drop\r\n  code😀  \r\nnext\r\nTail');
const candidateRaw = encode('  code😀  \nnext\nTail');
const sidecar = { schema: 'autobookforge.html-protected-rows.v1', html_sha256: hash(htmlRaw), txt_sha256: hash(txtRaw),
  row_count: 4, ranges: [{ start_row: 2, end_row: 3, kinds: ['pre'] }] };
const sideRaw = encode(JSON.stringify(sidecar));
const options = { remove_ads: false, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false };
const fidelity = {
  kind: 'cleaner-fidelity-protected-review-v1', source_sha256: hash(txtRaw), source_basename_sha256: hash(encode('projected.txt')),
  draft_utf8_sha256: hash(candidateRaw), source_basis: 'exact_utf8_projection', offset_unit: 'unicode_code_point',
  disposition: 'human_review_required_no_source_changes_or_approved_deletions', options, truncate: false, truncated: false,
  changed_span_count: 1, line_tallies: { equal_source_lines: 3, source_lines_in_changed_spans: 1, draft_lines_in_changed_spans: 0 },
  changed_spans: [{ alignment: 'delete', source: { first_line: 1, end_line_exclusive: 2, start: 0, end: 4 },
    draft: { first_line: 1, end_line_exclusive: 1, start: 0, end: 0 } }],
  protected_literal_rows: [{ source_row: 2, draft_row: 1 }, { source_row: 3, draft_row: 2 }],
};
const report = { schema: 'autobookforge.html-cleaner-review.v1', html_sha256: hash(htmlRaw), txt_sha256: hash(txtRaw),
  sidecar_sha256: hash(sideRaw), draft_utf8_sha256: hash(candidateRaw), protected_source_rows: 2, fidelity, publication_approved: false };
const reportRaw = encode(JSON.stringify(report));
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });

it('checks raw source/projected/sidecar/report/candidate pins, literal row bytes and contiguous in-order mapping', async () => {
  stub();
  try {
    const html = (await readHtmlCleanerFile('original.html', htmlRaw, 'html'))!;
    const txt = (await readHtmlCleanerFile('projected.txt', txtRaw, 'txt'))!;
    const side = (await readHtmlCleanerFile('rows.json', sideRaw, 'sidecar'))!;
    const candidate = (await readHtmlCleanerFile('candidate.txt', candidateRaw, 'candidate'))!;
    const actual = (await readHtmlCleanerFile('report.json', reportRaw, 'report'))!;
    const projection = verifyHtmlProjection(html, txt, side)!;
    expect(verifyHtmlProjection(html, { ...txt, sha: candidate.sha }, side)).toBeNull();
    const verified = (await verifyProtectedHtmlReview(projection, actual, candidate, options))!;
    expect(verified.mapped).toEqual([
      { source: 2, draft: 1, excerpt: '  code😀  ' }, { source: 3, draft: 2, excerpt: 'next' },
    ]);
    expect(verified.regions[0]).toMatchObject({ before: 'Drop', after: '' });
    for (const change of [
      { ...report, sidecar_sha256: html.sha },
      { ...report, fidelity: { ...fidelity, protected_literal_rows: [{ source_row: 2, draft_row: 2 }, { source_row: 3, draft_row: 1 }] } },
      { ...report, fidelity: { ...fidelity, protected_literal_rows: [{ source_row: 2, draft_row: 1 }] } },
      { ...report, fidelity: { ...fidelity, changed_spans: [{ ...fidelity.changed_spans[0],
        source: { ...fidelity.changed_spans[0].source, end: 3 } }] } },
    ]) {
      const malformed = (await readHtmlCleanerFile('report.json', encode(JSON.stringify(change)), 'report'))!;
      expect(await verifyProtectedHtmlReview(projection, malformed, candidate, options)).toBeNull();
    }
    const extract = buildRawHtmlProjectionCommand(html)!;
    expect(extract.indexOf(html.sha)).toBeLessThan(extract.indexOf('extract_saved_html.py'));
    expect(extract).toContain("--protected-rows './abf-html-protected.json'");
    const preview = buildProtectedHtmlReviewCommand(projection, options)!;
    expect(preview).toContain("review_saved_html_cleaner.py preview './original.html' './projected.txt' './rows.json'");
    const accepted = buildProtectedHtmlApprovalHandoff(projection, verified)!;
    expect(accepted.command.indexOf(candidate.sha)).toBeLessThan(accepted.command.indexOf('review_saved_html_cleaner.py'));
    expect(JSON.parse(accepted.decision).review_sha256).toBe(hash(reportRaw));
    expect(buildProtectedHtmlApprovalHandoff(projection, { ...verified, truncated: true })).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('never renders raw HTML and requires separate file pairs plus author decision before the accept command', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="html-cleaner-' + name + '"]');
  const button = (label: string) => [...host.querySelectorAll('button')].find(item => item.textContent === label)!;
  async function file(slot: string, filename: string, raw: ArrayBuffer) {
    const input = get<HTMLInputElement>(slot)!;
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name: filename, size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => input.dispatchEvent(new Event('change', { bubbles: true })));
  }
  try {
    await act(async () => root.render(createElement(StudioProtectedHtmlCleaner)));
    await act(async () => button('保存的 HTML：保护代码行清洗').click());
    await file('html', 'original.html', htmlRaw);
    expect(host.querySelector('script')).toBeNull();
    expect(host.textContent).not.toContain('not-a-dom-node');
    await file('txt', 'projected.txt', txtRaw);
    await file('sidecar', 'rows.json', sideRaw);
    expect(get<HTMLTextAreaElement>('preview-command')?.value).toContain('review_saved_html_cleaner.py preview');
    await file('report', 'report.json', reportRaw);
    expect(button('核对报告与候选').disabled).toBe(true);
    await file('candidate', 'candidate.txt', candidateRaw);
    await act(async () => button('核对报告与候选').click());
    expect(host.textContent).toContain('2 个保护行与候选逐字一致');
    expect(get('accept-command')).toBeNull();
    await act(async () => get('accept')!.click());
    expect(get<HTMLTextAreaElement>('accept-command')?.value).toContain('review_saved_html_cleaner.py accept');
    await file('candidate', 'candidate.txt', encode('tampered'));
    expect(get('accept-command')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove(); vi.unstubAllGlobals();
  }
});

// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioAuthorProtectedTxt } from '../components/StudioAuthorProtectedTxt';
import { authorProtectedApproval, authorProtectedPreviewCommand, prepareAuthorProtectedScope, sealAuthorProtectedScope,
  verifyAuthorProtectedReview, type AuthorProtectedRange } from './studioAuthorProtectedTxt';
import { readHtmlCleanerFile } from './studioProtectedHtmlCleaner';

const bytes = (value: string) => new TextEncoder().encode(value).buffer;
const pin = (raw: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(raw)).digest('hex');
const content = '\ufeffPoem 😀\r\nDrop\r\nTail', originalText = '\ufeff' + content;
const original = { name: "Author's manuscript.txt", text: originalText, sha: pin(bytes(originalText)) };
const draft = '\ufeffPoem 😀\nTail', rawDraft = bytes('\ufeff' + draft);
const ranges: AuthorProtectedRange[] = [{ start_row: 1, end_row: 1, kind: 'poetry' }];
const settings = { remove_ads: false, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false };
const n = (value: string) => [...value].length;
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, raw: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(raw)).digest()).buffer } });

const makeReport = (scopeSha: string) => ({
  schema: 'autobookforge.author-protected-cleaner-review.v1', source_sha256: original.sha, scope_sha256: scopeSha,
  projection_sha256: pin(bytes(content)), draft_utf8_projection_sha256: pin(bytes(draft)), candidate_sha256: pin(rawDraft),
  candidate_transport_bom: true, protected_source_rows: 1, publication_approved: false,
  fidelity: { kind: 'cleaner-fidelity-protected-review-v1', source_sha256: pin(bytes(content)),
    source_basename_sha256: pin(bytes(original.name)), draft_utf8_sha256: pin(bytes(draft)),
    source_basis: 'exact_utf8_projection', offset_unit: 'unicode_code_point',
    disposition: 'human_review_required_no_source_changes_or_approved_deletions', options: settings, truncated: false,
    changed_span_count: 1, line_tallies: { equal_source_lines: 2, source_lines_in_changed_spans: 1, draft_lines_in_changed_spans: 0 },
    changed_spans: [{ alignment: 'delete',
      source: { first_line: 2, end_line_exclusive: 3, start: n('\ufeffPoem 😀\r\n'), end: n('\ufeffPoem 😀\r\nDrop') },
      draft: { first_line: 2, end_line_exclusive: 2, start: n('\ufeffPoem 😀\n'), end: n('\ufeffPoem 😀\n') } }],
    protected_literal_rows: [{ source_row: 1, draft_row: 1 }],
  },
});

it('independently pins scope and actual projected candidate, preserving one authored FEFF beyond the transport BOM', async () => {
  stub();
  try {
    const scope = (await sealAuthorProtectedScope(original, ranges))!;
    expect(scope.projection).toBe(content);
    expect(prepareAuthorProtectedScope(original, [...ranges, { start_row: 1, end_row: 2, kind: 'code' }])).toBeNull();
    expect(await sealAuthorProtectedScope({ ...original, sha: 'a'.repeat(64) }, ranges)).toBeNull();
    const value = makeReport(scope.scopeSha);
    const report = (await readHtmlCleanerFile('review.json', bytes(JSON.stringify(value)), 'report'))!;
    const candidate = (await readHtmlCleanerFile('preview.txt', rawDraft, 'candidate'))!;
    const verified = (await verifyAuthorProtectedReview(original, scope, report, candidate, settings))!;
    expect(verified.preservedFeff).toBe(true);
    expect(verified.mapped).toEqual([{ source: 1, draft: 1, excerpt: '\ufeffPoem 😀' }]);
    expect(authorProtectedPreviewCommand(original, scope, settings)).toContain("review_author_protected_txt.py preview './Author''s manuscript.txt'");
    expect(authorProtectedApproval(original, scope, verified)?.command).toContain("review_author_protected_txt.py accept './Author''s manuscript.txt'");
    expect(authorProtectedApproval(original, scope, { ...verified, truncated: true })).toBeNull();
    for (const bad of [
      { ...value, candidate_transport_bom: false }, { ...value, draft_utf8_projection_sha256: original.sha },
      { ...value, fidelity: { ...value.fidelity, protected_literal_rows: [{ source_row: 1, draft_row: 2 }] } },
    ]) {
      const file = (await readHtmlCleanerFile('review.json', bytes(JSON.stringify(bad)), 'report'))!;
      expect(await verifyAuthorProtectedReview(original, scope, file, candidate, settings)).toBeNull();
    }
    const singleBom = (await readHtmlCleanerFile('preview.txt', bytes(draft), 'candidate'))!;
    const wrong = (await readHtmlCleanerFile('review.json', bytes(JSON.stringify({
      ...value, candidate_sha256: singleBom.sha,
    })), 'report'))!;
    expect(await verifyAuthorProtectedReview(original, scope, wrong, singleBom, settings)).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('requires human range declaration, actual report/candidate proof and separate accept consent', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="author-protected-' + name + '"]');
  const button = (label: string) => [...host.querySelectorAll('button')].find(item => item.textContent === label)!;
  async function input(name: string, value: string) {
    const node = get<HTMLInputElement>(name)!;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    await act(async () => { set.call(node, value); node.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  async function selectFile(name: string, leaf: string, raw: ArrayBuffer) {
    const node = get<HTMLInputElement>(name)!;
    Object.defineProperty(node, 'files', { configurable: true, value: [{ name: leaf, size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => node.dispatchEvent(new Event('change', { bubbles: true })));
  }
  try {
    await act(async () => root.render(createElement(StudioAuthorProtectedTxt, { original })));
    await act(async () => button('TXT 清洗：作者指定保护行').click());
    await input('first', '1'); await input('last', '1');
    const select = get<HTMLSelectElement>('kind')!;
    await act(async () => { select.value = 'poetry'; select.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(async () => button('明确添加保护范围').click());
    expect(get('preview-command')).toBeNull();
    await act(async () => button('核对范围并准备只读审阅').click());
    const rawScope = get<HTMLTextAreaElement>('scope')!.value;
    await selectFile('report', 'report.json', bytes(JSON.stringify(makeReport(pin(bytes(rawScope))))));
    expect(button('核对保护行与实际候选').disabled).toBe(true);
    await selectFile('candidate', 'preview.txt', rawDraft);
    await act(async () => button('核对保护行与实际候选').click());
    expect(get('accept-command')).toBeNull();
    expect(host.textContent).toContain('保留作者的起始 U+FEFF');
    await act(async () => get('accept')!.click());
    expect(get<HTMLTextAreaElement>('accept-command')?.value).toContain('tools/review_author_protected_txt.py accept');
    await act(async () => button('移除此范围').click());
    expect(get('preview-command')).toBeNull();
    expect(get('accept-command')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove(); vi.unstubAllGlobals();
  }
});

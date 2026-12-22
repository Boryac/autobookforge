// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioLongBookCleanerReview } from '../components/StudioLongBookCleanerReview';
import { buildLongBookReviewCommand, LONG_BOOK_LIMITS, readLongBookOriginal, readLongBookScope, verifyLongBookReview } from './studioLongBookCleaner';

const encode = (text: string) => new TextEncoder().encode(text).buffer;
const digest = (bytes: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const count = (value: string) => [...value].length;
const one = 'First 😀\r\nremove 😀\r\n', two = 'Second\r\n';
const raw = encode('\ufeff' + one + two), sourceSha = digest(raw);
const scopeDoc = { schema: 'autobookforge.cross-chapter-repetition-scope.v1', source_sha256: sourceSha,
  chapters: [{ line: 1, heading: 'First 😀' }, { line: 3, heading: 'Second' }], protected_ranges: [] };
const scopeRaw = encode(JSON.stringify(scopeDoc)), scopeSha = digest(scopeRaw);
const options = { remove_ads: false, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false };
const embedded = {
  kind: 'cleaner-fidelity-review-v1', source_sha256: digest(encode(one)), source_basename_sha256: digest(encode("Author's book.txt")),
  draft_utf8_sha256: digest(encode('First 😀')), options, truncated: false, changed_span_count: 1,
  source_basis: 'utf8_input_after_optional_bom', offset_unit: 'unicode_code_point',
  changed_spans: [{ alignment: 'delete',
    source: { first_line: 2, end_line_exclusive: 3, start: count('First 😀\r\n'), end: count('First 😀\r\nremove 😀') },
    draft: { first_line: 2, end_line_exclusive: 2, start: count('First 😀'), end: count('First 😀') },
  }],
};
const splitByte = 3 + encode(one).byteLength;
const report = {
  kind: 'confirmed-chapter-cleaner-review-v1', source_sha256: sourceSha, scope_sha256: scopeSha, confirmed_chapter_count: 2,
  selected_chapters: [1, 2], whole_book_reviewed: false, publication_approved: false, composition_or_merge_performed: false,
  candidate_files_written: false, disposition: 'selected_independent_chapter_review_only_no_approval_or_recombine',
  source_basis: 'utf8_input_after_optional_bom', offset_unit: 'unicode_code_point',
  byte_offset_basis: 'original_utf8_input_including_optional_bom', chapter_alignment_offsets: 'relative_to_each_chapter_slice',
  aggregate_state: 'selected_review_with_holds', held_chapters: 1, incomplete_chapters: 0, options,
  chapters: [{
    chapter_ordinal: 1, state: 'reviewed', source_sha256: embedded.source_sha256,
    source: { first_line: 1, end_line_exclusive: 3, start: 0, end: count(one),
      byte_start: 3, byte_end: splitByte, size_bytes: splitByte - 3, physical_lines: 2 },
    draft_utf8_sha256: embedded.draft_utf8_sha256, fidelity_report_sha256: digest(encode(JSON.stringify(embedded, null, 2) + '\n')),
    fidelity_report: embedded,
  }, {
    chapter_ordinal: 2, state: 'held', reason: 'empty_chapter_body', source_sha256: digest(encode(two)),
    source: { first_line: 3, end_line_exclusive: 4, start: count(one), end: count(one + two),
      byte_start: splitByte, byte_end: raw.byteLength, size_bytes: raw.byteLength - splitByte, physical_lines: 1 },
  }],
};
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });

it('pins source and scope including BOM/CRLF, verifies only selected chapter locations and nested report digest', async () => {
  stub();
  try {
    const original = (await readLongBookOriginal("Author's book.txt", raw))!, scope = (await readLongBookScope(original, 'scope.json', scopeRaw))!;
    expect(original.sha).toBe(sourceSha);
    expect(await readLongBookOriginal('oversize.txt', new Uint8Array(LONG_BOOK_LIMITS.source + 1).buffer)).toBeNull();
    expect(await readLongBookScope(original, 'scope.json', encode(JSON.stringify({ ...scopeDoc, chapters: [{ line: 1, heading: 'Wrong heading' }, scopeDoc.chapters[1]] })))).toBeNull();
    const cmd = buildLongBookReviewCommand(original, scope, [2, 1], options)!;
    expect(cmd).toContain("'./Author''s book.txt'");
    expect(cmd).toContain(' --chapter 1 --chapter 2 --profile no-ad-rules');
    expect(cmd.indexOf(scope.sha)).toBeLessThan(cmd.indexOf('review_cleaner_chapters.py'));
    const result = await verifyLongBookReview(original, scope, [1, 2], options, encode(JSON.stringify(report)));
    expect(result?.entries[0]?.locators?.[0]?.excerpt).toBe('remove 😀');
    expect(result?.entries[1]?.state).toBe('held');
    expect(await verifyLongBookReview(original, scope, [1], options, encode(JSON.stringify(report)))).toBeNull();
    expect(await verifyLongBookReview(original, scope, [1, 2], options, encode(JSON.stringify({
      ...report, chapters: [{ ...report.chapters[0], source_sha256: 'a'.repeat(64) }, report.chapters[1]],
    })))).toBeNull();
    expect(await verifyLongBookReview(original, scope, [1, 2], options, encode(JSON.stringify({
      ...report, chapters: [{ ...report.chapters[0], fidelity_report_sha256: 'a'.repeat(64) }, report.chapters[1]],
    })))).toBeNull();
    const incomplete = {
      ...embedded, truncated: true, changed_span_count: 65,
      changed_spans: Array.from({ length: 64 }, () => embedded.changed_spans[0]),
    };
    expect(await verifyLongBookReview(original, scope, [1, 2], options, encode(JSON.stringify({
      ...report, incomplete_chapters: 1, chapters: [{ ...report.chapters[0], state: 'review_incomplete',
        fidelity_report_sha256: digest(encode(JSON.stringify(incomplete, null, 2) + '\n')), fidelity_report: incomplete }, report.chapters[1]],
    })))).toBeNull(); // Reused overlapping locators must not pass even with a matching hash.
  } finally { vi.unstubAllGlobals(); }
});

it('keeps a genuine truncated chapter report read-only with a strict excerpt display cap', async () => {
  stub();
  try {
    const events = Array.from({ length: 65 }, (_, index) => ['remove ' + index, 'keep ' + index]).flat();
    const sourceRows = ['First', ...events], draftRows = ['First', ...events.filter((_, index) => index % 2 === 1)];
    const firstChapter = sourceRows.join('\n') + '\n', rawSource = encode(firstChapter + 'Second\n');
    const source = (await readLongBookOriginal("Author's book.txt", rawSource))!;
    const scope = (await readLongBookScope(source, 'scope.json', encode(JSON.stringify({
      ...scopeDoc, source_sha256: source.sha, chapters: [{ line: 1, heading: 'First' }, { line: sourceRows.length + 1, heading: 'Second' }],
    }))))!;
    const topSha = digest(encode(firstChapter)), draftSha = digest(encode(draftRows.join('\n')));
    const localSpans = sourceRows.slice(1).filter((_, i) => i % 2 === 0).slice(0, 64).map((value, i) => {
      const originalIndex = 1 + i * 2, draftIndex = 1 + i;
      const a = sourceRows.slice(0, originalIndex).join('\n').length + 1, b = draftRows.slice(0, draftIndex).join('\n').length + 1;
      return { alignment: 'delete', source: { first_line: originalIndex + 1, end_line_exclusive: originalIndex + 2, start: a, end: a + value.length },
        draft: { first_line: draftIndex + 1, end_line_exclusive: draftIndex + 1, start: b, end: b } };
    });
    const fidelity = { ...embedded, source_sha256: topSha, draft_utf8_sha256: draftSha, truncated: true,
      changed_span_count: 65, changed_spans: localSpans };
    const actual = { ...report, source_sha256: source.sha, scope_sha256: scope.sha, selected_chapters: [1],
      held_chapters: 0, incomplete_chapters: 1, chapters: [{
        chapter_ordinal: 1, state: 'review_incomplete', source_sha256: topSha, draft_utf8_sha256: draftSha,
        fidelity_report_sha256: digest(encode(JSON.stringify(fidelity, null, 2) + '\n')), fidelity_report: fidelity,
        source: { first_line: 1, end_line_exclusive: sourceRows.length + 1, start: 0, end: firstChapter.length, byte_start: 0,
          byte_end: firstChapter.length, size_bytes: firstChapter.length, physical_lines: sourceRows.length },
      }] };
    const verified = await verifyLongBookReview(source, scope, [1], options, encode(JSON.stringify(actual)));
    expect(verified?.entries[0]).toMatchObject({ state: 'review_incomplete', changedCount: 65, locatorCount: 64 });
    expect(verified?.entries[0].locators).toHaveLength(12);
  } finally { vi.unstubAllGlobals(); }
});
it('reads original/scope/report separately, only displays narrow excerpts and invalidates after selection changes', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]');
  async function file(name: string, filename: string, bytes: ArrayBuffer) {
    const field = get<HTMLInputElement>('long-cleaner-' + name)!;
    Object.defineProperty(field, 'files', { configurable: true, value: [{ name: filename, size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => field.dispatchEvent(new Event('change', { bubbles: true })));
  }
  try {
    await act(async () => root.render(createElement(StudioLongBookCleanerReview)));
    await act(async () => host.querySelector('button')!.click());
    await file('source', "Author's book.txt", raw);
    await file('scope', 'scope.json', scopeRaw);
    expect(get('long-cleaner-command')).toBeNull();
    await act(async () => get('long-cleaner-chapter-1')!.click());
    await act(async () => get('long-cleaner-chapter-2')!.click());
    expect(get<HTMLTextAreaElement>('long-cleaner-command')?.value).toContain(' --chapter 1 --chapter 2');
    expect(host.textContent).not.toContain('remove 😀');
    await file('report', 'review.json', encode(JSON.stringify(report)));
    expect(host.textContent).toContain('remove 😀');
    expect(host.textContent).toContain('正文为空');
    expect(host.textContent).not.toContain('approve_cleaner_chapters.py');
    await act(async () => get('long-cleaner-chapter-2')!.click());
    expect(host.textContent).not.toContain('remove 😀');
  } finally {
    await act(async () => root.unmount());
    host.remove(); vi.unstubAllGlobals();
  }
});

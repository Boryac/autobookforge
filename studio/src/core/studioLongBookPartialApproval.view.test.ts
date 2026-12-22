// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioLongBookPartialApproval } from '../components/StudioLongBookPartialApproval';
import { readLongBookOriginal, readLongBookScope, type ReviewChapter } from './studioLongBookCleaner';
import { buildChapterCandidateCommand, buildPartialChapterApprovalCommand, chapterApprovalDecision, chapterPage, CHAPTER_PAGE,
  verifyChapterCandidate, verifyChapterPreviewReceipt } from './studioLongBookPartialApproval';

const encode = (value: string) => new TextEncoder().encode(value).buffer;
const hash = (raw: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(raw)).digest('hex');
const first = 'First\r\n' + 'a'.repeat(CHAPTER_PAGE + 10) + ' tail\r\n';
const last = 'Second\r\nNever in the selected chapter.\r\n';
const draft = 'First\n' + 'b'.repeat(CHAPTER_PAGE + 10) + ' accepted tail\n';
const rawBook = encode('\ufeff' + first + last), rawDraft = encode(draft);
const chapter: ReviewChapter = { ordinal: 1, spanStart: 1, spanStop: 3, sourceSha: hash(encode(first)), earlyBoundary: false,
  byteStart: 3, byteEnd: 3 + encode(first).byteLength, state: 'reviewed', fidelitySha: 'f'.repeat(64), draftSha: hash(rawDraft) };
const held: ReviewChapter = { ordinal: 2, spanStart: 3, spanStop: 5, sourceSha: hash(encode(last)), earlyBoundary: false,
  byteStart: chapter.byteEnd, byteEnd: rawBook.byteLength, state: 'held', reason: 'empty_chapter_body' };
const report = { entries: [chapter, held], reportSha: 'a'.repeat(64), name: 'chapter-review.json' };
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, raw: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(raw)).digest()).buffer } });

async function fixture() {
  const source = (await readLongBookOriginal('book.txt', rawBook))!;
  const scope = (await readLongBookScope(source, 'scope.json', encode(JSON.stringify({
    schema: 'autobookforge.cross-chapter-repetition-scope.v1', source_sha256: source.sha,
    chapters: [{ line: 1, heading: 'First' }, { line: 3, heading: 'Second' }], protected_ranges: [],
  }))))!;
  const data = { schema: 'autobookforge.chapter-cleaner-preview-bundle.v1', source_sha256: source.sha, scope_sha256: scope.sha,
    report_sha256: report.reportSha, chapters: [{ chapter_ordinal: 1, file: 'chapter-0001-unapproved.txt', size_bytes: rawDraft.byteLength,
      source_sha256: chapter.sourceSha, fidelity_report_sha256: chapter.fidelitySha, draft_utf8_sha256: chapter.draftSha }],
    whole_book_reviewed: false, publication_approved: false, state: 'separate_unapproved_chapter_previews' };
  return { source, scope, data, raw: encode(JSON.stringify(data)) };
}
it('requires actual preview bytes and current receipt for complete chapters only; preserves bounded surrogate-safe review and exact decision pins', async () => {
  stub();
  try {
    const { source, scope, data, raw } = await fixture();
    expect(buildChapterCandidateCommand(source, scope, report, [2])).toBeNull();
    expect(buildChapterCandidateCommand(source, scope, report, [1])?.includes(" './abf-unapproved-chapter-previews' --chapter 1")).toBe(true);
    expect(await verifyChapterPreviewReceipt(source, scope, report, [1, 2], raw)).toBeNull();
    expect(await verifyChapterPreviewReceipt(source, scope, report, [1], encode(JSON.stringify({ ...data, report_sha256: 'b'.repeat(64) })))).toBeNull();
    const receipt = (await verifyChapterPreviewReceipt(source, scope, report, [1], raw))!;
    expect(await verifyChapterCandidate(source, receipt, 1, 'wrong.txt', rawDraft)).toBeNull();
    expect(await verifyChapterCandidate(source, receipt, 1, 'chapter-0001-unapproved.txt', encode(draft.replace('accepted', 'shuffled')))).toBeNull();
    const selected = (await verifyChapterCandidate(source, receipt, 1, 'chapter-0001-unapproved.txt', rawDraft))!;
    expect(selected.before).toBe(first);
    expect(selected.after).toBe(draft);
    const decision = chapterApprovalDecision(source, scope, report, [selected])!;
    expect(JSON.parse(decision).chapters).toEqual([{ chapter_ordinal: 1, decision: 'accept', source_sha256: chapter.sourceSha,
      fidelity_report_sha256: chapter.fidelitySha, draft_utf8_sha256: chapter.draftSha }]);
    const command = buildPartialChapterApprovalCommand(source, scope, report, hash(encode(decision)))!;
    expect(command).toContain("approve_cleaner_chapters.py './book.txt' './scope.json' './chapter-review.json' './abf-partial-chapter-decision.json' './abf-partially-cleaned-book.txt'");
    const str = 'a'.repeat(CHAPTER_PAGE - 1) + '😀z';
    expect(chapterPage(str, 0).endsWith('😀')).toBe(true);
    expect(chapterPage(str, 0) + chapterPage(str, 1)).toBe(str);
  } finally { vi.unstubAllGlobals(); }
});

it('receipt alone exposes no acceptance; selected chapter candidate is paginated and two separate decisions are required', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="partial-chapter-' + name + '"]');
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
  async function file(name: string, filename: string, bytes: ArrayBuffer) {
    const input = get<HTMLInputElement>(name)!;
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name: filename, size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => input.dispatchEvent(new Event('change', { bubbles: true })));
  }
  try {
    const { source, scope, raw } = await fixture();
    await act(async () => root.render(createElement(StudioLongBookPartialApproval, { source, scope, report })));
    await act(async () => button('逐章核对实际未批准候选').click());
    expect(get('wanted-2')).toBeNull();
    await act(async () => get('wanted-1')!.click());
    await file('receipt', 'receipt.json', raw);
    expect(get('accept-1')).toBeNull();
    expect(get('approve-command')).toBeNull();
    await file('candidate-1', 'chapter-0001-unapproved.txt', rawDraft);
    expect(get<HTMLTextAreaElement>('after')?.value.length).toBeLessThanOrEqual(CHAPTER_PAGE + 1);
    expect(get<HTMLTextAreaElement>('before')?.value).not.toContain('Never in the selected chapter.');
    await act(async () => button('下一页').click());
    expect(get<HTMLTextAreaElement>('after')?.value).toContain('accepted tail');
    await act(async () => get('accept-1')!.click());
    expect(get('approve-command')).toBeNull();
    await act(async () => get('final-consent')!.click());
    expect(get<HTMLTextAreaElement>('approve-command')?.value).toContain('tools/approve_cleaner_chapters.py');
    await file('candidate-1', 'chapter-0001-unapproved.txt', encode('tampered'));
    expect(get('approve-command')).toBeNull();
    expect(get('accept-1')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove(); vi.unstubAllGlobals();
  }
});

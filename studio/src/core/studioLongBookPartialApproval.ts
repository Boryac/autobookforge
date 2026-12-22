import type { LongBookOriginal, LongBookScope, ReviewChapter } from './studioLongBookCleaner';

const MAX_BUNDLE = 8 * 1024 * 1024;
export const CHAPTER_CANDIDATE_MAX = 1024 * 1024, CHAPTER_RECEIPT_MAX = 16 * 1024;
const SCHEMA = 'autobookforge.chapter-cleaner-preview-bundle.v1';
const DECISION = 'autobookforge.partial-cleaner-chapter-decision.v1';
const pin = (value: unknown): value is string => typeof value === 'string' && value.length === 64 && /^[a-f0-9]+$/.test(value);
const object = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);
const safeFile = (name: string, suffix: 'txt' | 'json') =>
  /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.(?:txt|json)(?![\s\S])/iu.test(name) &&
  name.toLowerCase().endsWith('.' + suffix) && !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(name);
const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
const decoder = () => new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });

export type SelectedChapterReview = { entries: ReviewChapter[]; reportSha: string; name: string };
export type CompleteChapter = ReviewChapter & { state: 'reviewed'; fidelitySha: string; draftSha: string };
export type ChapterPreviewReceipt = { sha: string; rows: Map<number, { name: string; bytes: number; chapter: CompleteChapter }> };
export type VerifiedChapterCandidate = { chapter: CompleteChapter; before: string; after: string; sha: string };
export const chapterName = (ordinal: number) => 'chapter-' + String(ordinal).padStart(4, '0') + '-unapproved.txt';
export function reviewedChapter(entry: ReviewChapter): entry is CompleteChapter {
  return entry.state === 'reviewed' && pin(entry.sourceSha) && pin(entry.fidelitySha) && pin(entry.draftSha);
}
export async function hashChapterPreview(raw: ArrayBuffer | Uint8Array<ArrayBuffer>) {
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', raw));
  return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
}

function completeSubset(report: SelectedChapterReview, selected: readonly number[]) {
  if (selected.length < 1 || selected.length > 8 || selected.some(id => !Number.isSafeInteger(id) || id < 1) ||
      new Set(selected).size !== selected.length) return null;
  const eligible = new Map(report.entries.filter(reviewedChapter).map(entry => [entry.ordinal, entry]));
  const ordered = [...selected].sort((a,b) => a-b);
  return ordered.every(id => eligible.has(id)) ? ordered.map(id => eligible.get(id)!) : null;
}

export async function verifyChapterPreviewReceipt(source: LongBookOriginal, scope: LongBookScope, report: SelectedChapterReview,
  selected: readonly number[], raw: ArrayBuffer): Promise<ChapterPreviewReceipt | null> {
  const expected = completeSubset(report, selected);
  if (!expected || source.sha !== scope.sourceSha || !raw.byteLength || raw.byteLength > CHAPTER_RECEIPT_MAX) return null;
  try {
    const receipt: unknown = JSON.parse(decoder().decode(raw));
    if (!object(receipt) || Object.keys(receipt).length !== 8 || receipt.schema !== SCHEMA ||
        receipt.state !== 'separate_unapproved_chapter_previews' || receipt.source_sha256 !== source.sha ||
        receipt.scope_sha256 !== scope.sha || receipt.report_sha256 !== report.reportSha ||
        receipt.whole_book_reviewed !== false || receipt.publication_approved !== false ||
        !Array.isArray(receipt.chapters) || receipt.chapters.length !== expected.length) return null;
    const rows: ChapterPreviewReceipt['rows'] = new Map();
    let total = 0;
    for (const [index, row] of receipt.chapters.entries()) {
      const chapter = expected[index], file = chapterName(chapter.ordinal);
      if (!object(row) || Object.keys(row).length !== 6 || row.chapter_ordinal !== chapter.ordinal || row.file !== file ||
          row.source_sha256 !== chapter.sourceSha || row.fidelity_report_sha256 !== chapter.fidelitySha ||
          row.draft_utf8_sha256 !== chapter.draftSha || typeof row.size_bytes !== 'number' ||
          !Number.isSafeInteger(row.size_bytes) || row.size_bytes < 1 || row.size_bytes > CHAPTER_CANDIDATE_MAX) return null;
      total += row.size_bytes;
      if (total > MAX_BUNDLE) return null;
      rows.set(chapter.ordinal, { name: file, bytes: row.size_bytes, chapter });
    }
    return { rows, sha: await hashChapterPreview(raw) };
  } catch { return null; }
}

function bodyWindow(text: string) {
  const endHead = text.indexOf('\n');
  if (endHead < 0) return null;
  const heading = text.slice(0, endHead).replace(/\r$/u, '');
  let from = -1, to = -1, offset = endHead + 1;
  for (const row of text.slice(offset).split('\n')) {
    const body = row.replace(/\r$/u, '');
    if (body.trim()) { if (from < 0) from = offset; to = offset + body.length; }
    offset += row.length + 1;
  }
  return from < 0 ? null : { heading, body: text.slice(from, to) };
}

export async function verifyChapterCandidate(source: LongBookOriginal, receipt: ChapterPreviewReceipt, ordinal: number,
  name: string, raw: ArrayBuffer): Promise<VerifiedChapterCandidate | null> {
  const item = receipt.rows.get(ordinal);
  if (!item || name !== item.name || raw.byteLength !== item.bytes || raw.byteLength > CHAPTER_CANDIDATE_MAX ||
      item.chapter.byteStart < 0 || item.chapter.byteEnd <= item.chapter.byteStart || item.chapter.byteEnd > source.bytes.length) return null;
  try {
    const sourceBytes = source.bytes.subarray(item.chapter.byteStart, item.chapter.byteEnd);
    const [sourceSha, draftSha] = await Promise.all([hashChapterPreview(sourceBytes), hashChapterPreview(raw)]);
    if (sourceSha !== item.chapter.sourceSha || draftSha !== item.chapter.draftSha) return null;
    const before = decoder().decode(sourceBytes), after = decoder().decode(raw);
    const a = bodyWindow(before), b = bodyWindow(after);
    if (!a || !b || after.includes('\0') || a.heading !== b.heading || a.body === b.body) return null;
    return { chapter: item.chapter, before, after, sha: draftSha };
  } catch { return null; }
}

function pinnedCommands(source: LongBookOriginal, scope: LongBookScope, report: SelectedChapterReview, suffix: string,
  decisionSha?: string) {
  if (!safeFile(source.name, 'txt') || !safeFile(scope.name, 'json') || !safeFile(report.name, 'json') ||
      source.sha !== scope.sourceSha || ![source.sha, scope.sha, report.reportSha].every(pin) ||
      (decisionSha !== undefined && !pin(decisionSha))) return null;
  const args = [source.name, scope.name, report.name].map(local).join(' ');
  const hashes = [{ name: source.name, sha: source.sha }, { name: scope.name, sha: scope.sha }, { name: report.name, sha: report.reportSha }];
  if (decisionSha) hashes.push({ name: 'abf-partial-chapter-decision.json', sha: decisionSha });
  return [
    '& {',
    ...hashes.map(file => "  if ((Get-FileHash -LiteralPath " + local(file.name) + " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" +
      file.sha + "') { throw 'Chapter approval input changed from reviewed bytes.' }"),
    '  python ' + (decisionSha ? 'tools/approve_cleaner_chapters.py ' : 'tools/prepare_reviewed_chapter_candidates.py ') + args + ' ' + suffix,
    '}',
  ].join('\n');
}

export function buildChapterCandidateCommand(source: LongBookOriginal, scope: LongBookScope, report: SelectedChapterReview, chosen: readonly number[]) {
  const list = completeSubset(report, chosen);
  return list ? pinnedCommands(source, scope, report, "'./abf-unapproved-chapter-previews'" +
    list.map(chapter => ' --chapter ' + chapter.ordinal).join('')) : null;
}

export function chapterApprovalDecision(source: LongBookOriginal, scope: LongBookScope, report: SelectedChapterReview,
  candidates: readonly VerifiedChapterCandidate[]) {
  const chapters = completeSubset(report, candidates.map(candidate => candidate.chapter.ordinal));
  if (!chapters || scope.sourceSha !== source.sha) return null;
  const byOrdinal = new Map(candidates.map(item => [item.chapter.ordinal, item]));
  if (chapters.some(chapter => {
    const candidate = byOrdinal.get(chapter.ordinal)!;
    return candidate.sha !== chapter.draftSha || candidate.chapter.fidelitySha !== chapter.fidelitySha ||
      candidate.chapter.sourceSha !== chapter.sourceSha;
  })) return null;
  return JSON.stringify({
    schema: DECISION, source_sha256: source.sha, scope_sha256: scope.sha, report_sha256: report.reportSha,
    chapters: chapters.map(chapter => ({
      chapter_ordinal: chapter.ordinal, decision: 'accept', source_sha256: chapter.sourceSha,
      fidelity_report_sha256: chapter.fidelitySha, draft_utf8_sha256: chapter.draftSha,
    })),
  }, null, 2) + '\n';
}

export function buildPartialChapterApprovalCommand(source: LongBookOriginal, scope: LongBookScope, report: SelectedChapterReview,
  decisionSha: string) {
  const output = source.name.toLowerCase() === 'abf-partially-cleaned-book.txt' ? './abf-partially-cleaned-book-new.txt' :
    './abf-partially-cleaned-book.txt';
  return pinnedCommands(source, scope, report, "'./abf-partial-chapter-decision.json' '" + output + "'", decisionSha);
}

export const CHAPTER_PAGE = 4096;
export function chapterPage(text: string, page: number) {
  const bound = (target: number) => {
    if (target >= text.length) return text.length;
    return target > 0 && /[\udc00-\udfff]/.test(text[target]) && /[\ud800-\udbff]/.test(text[target - 1]) ? target + 1 : target;
  };
  return text.slice(bound(page * CHAPTER_PAGE), bound((page + 1) * CHAPTER_PAGE));
}

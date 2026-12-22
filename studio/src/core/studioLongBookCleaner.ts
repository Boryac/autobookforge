import type { ProductionCleanerOptions } from './studioProductionCleaner';

export const LONG_BOOK_LIMITS = { source: 8 * 1024 * 1024, scope: 32 * 1024, report: 512 * 1024 };
const MAX_LINES = 80_000, MAX_CHAPTERS = 128, MAX_SELECTED = 8, MAX_FIDELITY_LINES = 2400;
const MAX_DRAFT_OFFSETS = 512 * 1024 + 16 * 1024;
const FLAGS = ['remove_ads', 'normalize_spaces', 'smart_linebreak', 'paragraph_indent'] as const;
const RANGE_KINDS = new Set(['poetry', 'citation', 'code', 'formula', 'control', 'other']);
const HOLD_REASONS = new Set(['chapter_byte_budget', 'chapter_line_budget', 'empty_chapter_body',
  'authored_protected_ranges_not_supported_by_cleaner', 'cleaner_comparison_budget_or_validation']);
const object = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);
const pin = (value: unknown): value is string => typeof value === 'string' && value.length === 64 && /^[a-f0-9]+$/.test(value);
const integer = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value);
const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
const safeFile = (name: string, suffix: 'txt' | 'json') =>
  /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.(?:txt|json)(?![\s\S])/iu.test(name) &&
  name.toLowerCase().endsWith('.' + suffix) && !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(name);
const decoder = () => new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const json = (raw: ArrayBuffer): unknown => JSON.parse(decoder().decode(raw));
const utf8 = (text: string) => new TextEncoder().encode(text);
async function sha(raw: ArrayBuffer | Uint8Array<ArrayBuffer>) {
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', raw));
  return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
}
export type LongBookOriginal = { name: string; bytes: Uint8Array<ArrayBuffer>; sha: string;
  byteOffsets: Uint32Array; pointOffsets: Uint32Array; codePoints: number };
export type LongBookScope = { name: string; sha: string; sourceSha: string; chapters: { line: number; heading: string }[];
  protected: { start: number; end: number }[] };

export async function readLongBookOriginal(name: string, raw: ArrayBuffer): Promise<LongBookOriginal | null> {
  if (!name.toLowerCase().endsWith('.txt') || !raw.byteLength || raw.byteLength > LONG_BOOK_LIMITS.source) return null;
  try {
    const bytes = new Uint8Array(raw), validator = decoder();
    for (let start = 0; start < bytes.length; start += 65536) validator.decode(bytes.subarray(start, start + 65536), { stream: true });
    validator.decode();
    const bookStart = bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf ? 3 : 0;
    const byteOffsets = new Uint32Array(MAX_LINES), pointOffsets = new Uint32Array(MAX_LINES);
    let lines = 1, codePoints = 0;
    byteOffsets[0] = bookStart;
    for (let i = bookStart; i < bytes.length; i++) {
      const byte = bytes[i];
      if (byte === 0 || (byte === 13 && bytes[i + 1] !== 10)) return null;
      if ((byte & 0xc0) !== 0x80) codePoints++;
      if (byte === 10) {
        if (lines >= MAX_LINES) return null;
        byteOffsets[lines] = i + 1; pointOffsets[lines] = codePoints; lines++;
      }
    }
    return { name, bytes, sha: await sha(raw), byteOffsets: byteOffsets.slice(0, lines),
      pointOffsets: pointOffsets.slice(0, lines), codePoints };
  } catch { return null; }
}

function lineBody(source: LongBookOriginal, line: number) {
  const start = source.byteOffsets[line], next = source.byteOffsets[line + 1] ?? source.bytes.length;
  let end = next, pointEnd = source.pointOffsets[line + 1] ?? source.codePoints;
  while (end > start && (source.bytes[end - 1] === 13 || source.bytes[end - 1] === 10)) { end--; pointEnd--; }
  return { start, end, pointEnd };
}

export async function readLongBookScope(source: LongBookOriginal, name: string, raw: ArrayBuffer): Promise<LongBookScope | null> {
  if (!name.toLowerCase().endsWith('.json') || !raw.byteLength || raw.byteLength > LONG_BOOK_LIMITS.scope) return null;
  try {
    const value = json(raw);
    if (!object(value) || value.schema !== 'autobookforge.cross-chapter-repetition-scope.v1' ||
        value.source_sha256 !== source.sha || Object.keys(value).length !== 4 || !Array.isArray(value.chapters) ||
        value.chapters.length < 2 || value.chapters.length > MAX_CHAPTERS || !Array.isArray(value.protected_ranges) ||
        value.protected_ranges.length > 64) return null;
    let last = 0;
    const chapters: LongBookScope['chapters'] = [], ranges: LongBookScope['protected'] = [];
    for (const row of value.chapters) {
      if (!object(row) || Object.keys(row).length !== 2 || !integer(row.line) || row.line <= last ||
          row.line > source.byteOffsets.length || typeof row.heading !== 'string' || !row.heading.trim() ||
          [...row.heading].length > 256 || /[\p{C}\p{Zl}\p{Zp}]/u.test(row.heading)) return null;
      const { start, end } = lineBody(source, row.line - 1);
      if (end - start > 1024 || decoder().decode(source.bytes.subarray(start, end)) !== row.heading) return null;
      chapters.push({ line: row.line, heading: row.heading }); last = row.line;
    }
    last = 0;
    for (const row of value.protected_ranges) {
      if (!object(row) || Object.keys(row).length !== 3 || !integer(row.start_line) || !integer(row.end_line) ||
          row.start_line <= last || row.end_line < row.start_line || row.end_line > source.byteOffsets.length ||
          typeof row.kind !== 'string' || !RANGE_KINDS.has(row.kind) ||
          chapters.some(chapter => chapter.line >= (row.start_line as number) && chapter.line <= (row.end_line as number))) return null;
      ranges.push({ start: row.start_line, end: row.end_line }); last = row.end_line;
    }
    return { name, sha: await sha(raw), sourceSha: source.sha, chapters, protected: ranges };
  } catch { return null; }
}

function validSelection(scope: LongBookScope, selection: readonly number[]) {
  return selection.length >= 1 && selection.length <= MAX_SELECTED && new Set(selection).size === selection.length &&
    selection.every(value => integer(value) && value >= 1 && value <= scope.chapters.length) ? [...selection].sort((a,b) => a-b) : null;
}

export function buildLongBookReviewCommand(source: LongBookOriginal, scope: LongBookScope, selection: readonly number[],
  options: ProductionCleanerOptions) {
  const ordinals = validSelection(scope, selection);
  if (!ordinals || scope.sourceSha !== source.sha || !safeFile(source.name, 'txt') || !safeFile(scope.name, 'json') ||
      !pin(source.sha) || !pin(scope.sha)) return null;
  const name = scope.name.toLowerCase() === 'abf-chapter-cleaning-review.json' ?
    'abf-chapter-cleaning-review-new.json' : 'abf-chapter-cleaning-review.json';
  return [
    '& {',
    ...[{ name: source.name, sha: source.sha }, scope].map(file =>
      "  if ((Get-FileHash -LiteralPath " + local(file.name) + " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" +
      file.sha + "') { throw 'Input bytes differ from the reviewed chapter scope.' }"),
    '  python tools/review_cleaner_chapters.py ' + local(source.name) + ' ' + local(scope.name) + ' ' +
      local(name) + ordinals.map(ordinal => ' --chapter ' + ordinal).join('') +
      ' --profile ' + (options.remove_ads ? 'with-ad-rules' : 'no-ad-rules') +
      (options.normalize_spaces ? ' --normalize-spaces' : '') + (options.smart_linebreak ? ' --smart-linebreak' : '') +
      (options.paragraph_indent ? ' --paragraph-indent' : ''),
    '}',
  ].join('\n');
}

function optsEqual(value: unknown, expected: ProductionCleanerOptions) {
  return object(value) && Object.keys(value).length === FLAGS.length && FLAGS.every(flag => value[flag] === expected[flag]);
}
function canonicalReport(value: unknown) {
  return JSON.stringify(value, null, 2).replace(/[\x7f-\uffff]/g, char =>
    '\\u' + char.charCodeAt(0).toString(16).padStart(4, '0')) + '\n';
}
type ReviewLocation = { first: number; stop: number; draftFirst: number; draftStop: number; excerpt: string };
export type ReviewChapter = { ordinal: number; spanStart: number; spanStop: number; sourceSha: string; earlyBoundary: boolean;
  byteStart: number; byteEnd: number;
  state: 'held' | 'review_incomplete' | 'reviewed'; reason?: string; draftSha?: string; fidelitySha?: string;
  changedCount?: number; locatorCount?: number; locators?: ReviewLocation[] };

function range(input: unknown, max: number) {
  if (!object(input) || !integer(input.first_line) || !integer(input.end_line_exclusive) || !integer(input.start) ||
      !integer(input.end) || input.first_line < 1 || input.end_line_exclusive < input.first_line ||
      input.end_line_exclusive > max + 1 || input.start < 0 || input.end < input.start) return null;
  return { first: input.first_line, stop: input.end_line_exclusive, start: input.start, end: input.end };
}

export async function verifyLongBookReview(source: LongBookOriginal, scope: LongBookScope, requested: readonly number[],
  options: ProductionCleanerOptions, raw: ArrayBuffer): Promise<{ entries: ReviewChapter[]; reportSha: string } | null> {
  const selected = validSelection(scope, requested);
  if (!selected || scope.sourceSha !== source.sha || !raw.byteLength || raw.byteLength > LONG_BOOK_LIMITS.report) return null;
  try {
    const doc = json(raw);
    if (!object(doc) || doc.kind !== 'confirmed-chapter-cleaner-review-v1' || doc.source_sha256 !== source.sha ||
        doc.scope_sha256 !== scope.sha || doc.confirmed_chapter_count !== scope.chapters.length ||
        doc.whole_book_reviewed !== false || doc.publication_approved !== false || doc.composition_or_merge_performed !== false ||
        doc.candidate_files_written !== false || doc.disposition !== 'selected_independent_chapter_review_only_no_approval_or_recombine' ||
        doc.source_basis !== 'utf8_input_after_optional_bom' || doc.offset_unit !== 'unicode_code_point' ||
        doc.byte_offset_basis !== 'original_utf8_input_including_optional_bom' || doc.chapter_alignment_offsets !== 'relative_to_each_chapter_slice' ||
        !optsEqual(doc.options, options) || !Array.isArray(doc.selected_chapters) ||
        doc.selected_chapters.length !== selected.length || doc.selected_chapters.some((item, i) => item !== selected[i]) ||
        !Array.isArray(doc.chapters) || doc.chapters.length !== selected.length) return null;
    const basenameSha = await sha(utf8(source.name)), result: ReviewChapter[] = [];
    for (const [index, chapter] of doc.chapters.entries()) {
      const ordinal = selected[index], head = scope.chapters[ordinal - 1].line - 1;
      const next = scope.chapters[ordinal]?.line ? scope.chapters[ordinal].line - 1 : source.byteOffsets.length;
      const info = object(chapter) ? chapter.source : null;
      if (!object(chapter) || !object(info) || chapter.chapter_ordinal !== ordinal ||
          !pin(chapter.source_sha256) || !integer(info.physical_lines) || info.physical_lines < 1 ||
          head + info.physical_lines > next || info.first_line !== head + 1 ||
          info.end_line_exclusive !== head + 1 + info.physical_lines) return null;
      const stop = head + info.physical_lines;
      const start = source.byteOffsets[head], end = source.byteOffsets[stop] ?? source.bytes.length;
      const startPoint = source.pointOffsets[head], endPoint = source.pointOffsets[stop] ?? source.codePoints;
      const ordinaryEnd = source.byteOffsets[next] ?? source.bytes.length;
      if (info.byte_start !== start || info.byte_end !== end || info.start !== startPoint || info.end !== endPoint ||
          info.size_bytes !== end - start || end <= start || end > ordinaryEnd ||
          chapter.source_sha256 !== await sha(source.bytes.subarray(start,end))) return null;
      const evidence = { ordinal, spanStart: head + 1, spanStop: stop + 1, sourceSha: chapter.source_sha256,
        byteStart: start, byteEnd: end, earlyBoundary: end < ordinaryEnd };
      if (chapter.state === 'held') {
        if (typeof chapter.reason !== 'string' || !HOLD_REASONS.has(chapter.reason) ||
            'fidelity_report' in chapter || 'draft_utf8_sha256' in chapter) return null;
        result.push({ ...evidence, state: 'held', reason: chapter.reason }); continue;
      }
      const fidelity = chapter.fidelity_report;
      if ((chapter.state !== 'reviewed' && chapter.state !== 'review_incomplete') || info.physical_lines > MAX_FIDELITY_LINES ||
          info.size_bytes > 512 * 1024 || scope.protected.some(item => item.end > head + 1 && item.start <= stop) ||
          !object(fidelity) || fidelity.kind !== 'cleaner-fidelity-review-v1' || fidelity.source_sha256 !== chapter.source_sha256 ||
          fidelity.source_basename_sha256 !== basenameSha || !pin(chapter.fidelity_report_sha256) ||
          !pin(chapter.draft_utf8_sha256) || fidelity.draft_utf8_sha256 !== chapter.draft_utf8_sha256 ||
          fidelity.source_basis !== 'utf8_input_after_optional_bom' || fidelity.offset_unit !== 'unicode_code_point' ||
          !optsEqual(fidelity.options, options) || typeof fidelity.truncated !== 'boolean' ||
          (chapter.state === 'review_incomplete') !== fidelity.truncated || !integer(fidelity.changed_span_count) ||
          fidelity.changed_span_count < 0 || !Array.isArray(fidelity.changed_spans) ||
          fidelity.changed_spans.length !== Math.min(64, fidelity.changed_span_count) ||
          fidelity.truncated !== (fidelity.changed_span_count > 64) ||
          await sha(utf8(canonicalReport(fidelity))) !== chapter.fidelity_report_sha256) return null;
      let lastOriginal = 1, lastDraft = 1, count = 0;
      const locators: ReviewLocation[] = [];
      for (const entry of fidelity.changed_spans) {
        if (!object(entry) || (entry.alignment !== 'delete' && entry.alignment !== 'insert' && entry.alignment !== 'replace')) return null;
        const from = range(entry.source, info.physical_lines), to = range(entry.draft, MAX_FIDELITY_LINES);
        if (!from || !to || from.first < lastOriginal || to.first < lastDraft || to.end > MAX_DRAFT_OFFSETS ||
            from.first - lastOriginal !== to.first - lastDraft ||
            (entry.alignment === 'delete' ? from.first === from.stop || to.first !== to.stop :
              entry.alignment === 'insert' ? from.first !== from.stop || to.first === to.stop :
              from.first === from.stop || to.first === to.stop)) return null;
        const fromHead = head + from.first - 1;
        const actualStart = from.first <= info.physical_lines ? source.pointOffsets[fromHead] : endPoint;
        const fromEnd = from.stop > from.first ? lineBody(source, head + from.stop - 2).pointEnd : actualStart;
        if (from.start !== actualStart - startPoint || from.end !== fromEnd - startPoint) return null;
        if (count++ < 12) {
          const excerptStart = from.first < from.stop ? source.byteOffsets[fromHead] : end;
          const excerptEnd = from.first < from.stop ? lineBody(source, head + from.stop - 2).end : end;
          const excerpt = decoder().decode(source.bytes.subarray(excerptStart, Math.min(excerptEnd, excerptStart + 640)), { stream: true });
          locators.push({ first: head + from.first, stop: head + from.stop, draftFirst: to.first, draftStop: to.stop,
            excerpt: [...excerpt].slice(0, 160).join('') });
        }
        lastOriginal = from.stop; lastDraft = to.stop;
      }
      result.push({ ...evidence, state: chapter.state, draftSha: chapter.draft_utf8_sha256, fidelitySha: chapter.fidelity_report_sha256,
        changedCount: fidelity.changed_span_count, locatorCount: fidelity.changed_spans.length, locators });
    }
    const held = result.filter(chapter => chapter.state === 'held').length;
    const incomplete = result.filter(chapter => chapter.state === 'review_incomplete').length;
    if (doc.held_chapters !== held || doc.incomplete_chapters !== incomplete ||
        doc.aggregate_state !== (held || incomplete ? 'selected_review_with_holds' : 'selected_review')) return null;
    return { entries: result, reportSha: await sha(raw) };
  } catch { return null; }
}

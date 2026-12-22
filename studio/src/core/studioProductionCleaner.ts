const REPORT_LIMIT = 64 * 1024;
const DRAFT_LIMIT = 512 * 1024;
const MAX_LINES = 2400;
const FILE_OPTIONS = ['remove_ads', 'normalize_spaces', 'smart_linebreak', 'paragraph_indent'] as const;
export type ProductionCleanerOptions = Record<typeof FILE_OPTIONS[number], boolean>;
export type CleanerOriginal = { name: string; text: string; sha: string };
export type CleanerReviewRegion = { alignment: 'delete' | 'insert' | 'replace'; before: string; after: string;
  sourceFirst: number; sourceStop: number; draftFirst: number; draftStop: number };
type PhysicalLine = { text: string; offset: number; end: number; from: number; to: number };
type VerifiedReview = { regions: CleanerReviewRegion[]; draft: string; reportSha: string; draftSha: string;
  options: ProductionCleanerOptions; lineEndingsChanged: boolean; truncated: boolean };

const literalSha = (sha: string) => sha.length === 64 && /^[a-f0-9]+$/.test(sha);
const isRecord = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);
const safeName = (name: string, extension: 'txt' | 'json') => /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.(?:txt|json)(?![\s\S])/iu.test(name) &&
  name.toLowerCase().endsWith('.' + extension) && !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(name);
const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
export const CLEANER_REPORT_MAX = REPORT_LIMIT;
export const CLEANER_DRAFT_MAX = DRAFT_LIMIT;

async function sha(bytes: ArrayBuffer) {
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
  return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
}
function physical(text: string) {
  const rows: PhysicalLine[] = [];
  let utf16 = 0, points = 0;
  function add(tail: number) {
    const body = text.slice(utf16, tail);
    const end = points + [...body].length;
    rows.push({ text: body, offset: points, end, from: utf16, to: tail });
    points = end;
  }
  for (const match of text.matchAll(/\r\n|\r|\n/g)) {
    if (rows.length >= MAX_LINES) return null;
    add(match.index);
    utf16 = match.index + match[0].length;
    points += match[0].length; // CR and LF are each one code point.
  }
  if (utf16 < text.length) {
    if (rows.length >= MAX_LINES) return null;
    add(text.length);
  }
  return { rows, points };
}
function parseSpan(input: unknown, view: NonNullable<ReturnType<typeof physical>>, text: string) {
  if (!isRecord(input)) return null;
  const first = input.first_line, stop = input.end_line_exclusive;
  if (typeof first !== 'number' || typeof stop !== 'number' || !Number.isInteger(first) || !Number.isInteger(stop) ||
      first < 1 || stop < first || stop > view.rows.length + 1) return null;
  const start = view.rows[first - 1], end = view.rows[stop - 2];
  if (input.start !== (start?.offset ?? view.points) ||
      input.end !== (stop > first ? end.end : start?.offset ?? view.points)) return null;
  return { start: first - 1, stop: stop - 1, snippet: stop > first ? text.slice(start.from, end.to) : '' };
}

export function cleanerProductionPreviewCommand(original: CleanerOriginal, options: ProductionCleanerOptions) {
  if (!safeName(original.name, 'txt') || !literalSha(original.sha)) return null;
  const flags = (options.normalize_spaces ? ' --normalize-spaces' : '') +
    (options.smart_linebreak ? ' --smart-linebreak' : '') + (options.paragraph_indent ? ' --paragraph-indent' : '');
  return 'python tools/review_cleaner_fidelity.py ' + local(original.name) + " './abf-cleaner-fidelity.json' --profile " +
    (options.remove_ads ? 'with-ad-rules' : 'no-ad-rules') + flags +
    " --source-sha256 " + original.sha + " --draft-preview './abf-cleaner-candidate.txt'";
}

export async function verifyProductionCleaner(original: CleanerOriginal, reportBytes: ArrayBuffer, draftBytes: ArrayBuffer,
  protectedProjection = false, allowTruncated = protectedProjection): Promise<VerifiedReview | null> {
  if (!reportBytes.byteLength || reportBytes.byteLength > (protectedProjection ? 256 * 1024 : REPORT_LIMIT) ||
      !draftBytes.byteLength || draftBytes.byteLength > (protectedProjection ? DRAFT_LIMIT * 2 : DRAFT_LIMIT)) return null;
  try {
    const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
    const report: unknown = JSON.parse(decoder.decode(reportBytes)), draft = decoder.decode(draftBytes);
    if (!isRecord(report) || report.kind !== (protectedProjection ? 'cleaner-fidelity-protected-review-v1' : 'cleaner-fidelity-review-v1') ||
        typeof report.truncated !== 'boolean' || (!allowTruncated && report.truncated) ||
        report.disposition !== 'human_review_required_no_source_changes_or_approved_deletions' || !isRecord(report.line_tallies) ||
        report.source_basis !== (protectedProjection ? 'exact_utf8_projection' : 'utf8_input_after_optional_bom') || report.offset_unit !== 'unicode_code_point' ||
        report.source_sha256 !== original.sha || draft.includes('\0') || !isRecord(report.options) ||
        Object.keys(report.options).length !== FILE_OPTIONS.length || !Array.isArray(report.changed_spans) ||
        typeof report.changed_span_count !== 'number' || !Number.isInteger(report.changed_span_count) ||
        report.changed_span_count < 0 || report.changed_span_count > MAX_LINES * 2 ||
        report.changed_spans.length !== Math.min(64, report.changed_span_count) ||
        report.truncated !== (report.changed_span_count > 64)) return null;
    const options = {} as ProductionCleanerOptions;
    for (const flag of FILE_OPTIONS) {
      const value = report.options[flag];
      if (typeof value !== 'boolean') return null;
      options[flag] = value;
    }
    const [basenameSha, draftSha, reportSha] = await Promise.all([
      sha(new TextEncoder().encode(original.name).buffer), sha(draftBytes), sha(reportBytes),
    ]);
    if (basenameSha !== report.source_basename_sha256 || draftSha !== report.draft_utf8_sha256) return null;

    const text = !protectedProjection && original.text.startsWith('\ufeff') ? original.text.slice(1) : original.text;
    const before = physical(text), after = physical(draft);
    if (!before || !after) return null;
    let sourceCursor = 0, draftCursor = 0, sourceChanged = 0, draftChanged = 0;
    const regions: CleanerReviewRegion[] = [];
    const sameGap = (sourceFrom: number, sourceTo: number, draftFrom: number, draftTo: number) =>
      sourceTo - sourceFrom === draftTo - draftFrom &&
      before.rows.slice(sourceFrom, sourceTo).every((row, index) => row.text === after.rows[draftFrom + index].text);
    for (const span of report.changed_spans) {
      if (!isRecord(span) || (span.alignment !== 'insert' && span.alignment !== 'delete' && span.alignment !== 'replace')) return null;
      const a = parseSpan(span.source, before, text), b = parseSpan(span.draft, after, draft);
      if (!a || !b || a.start < sourceCursor || b.start < draftCursor || !sameGap(sourceCursor, a.start, draftCursor, b.start)) return null;
      if (span.alignment === 'insert' ? a.start !== a.stop || b.start === b.stop :
          span.alignment === 'delete' ? a.start === a.stop || b.start !== b.stop :
          a.start === a.stop || b.start === b.stop || sameGap(a.start, a.stop, b.start, b.stop)) return null;
      regions.push({ alignment: span.alignment, before: a.snippet, after: b.snippet, sourceFirst: a.start + 1,
        sourceStop: a.stop + 1, draftFirst: b.start + 1, draftStop: b.stop + 1 });
      sourceChanged += a.stop - a.start; draftChanged += b.stop - b.start;
      sourceCursor = a.stop; draftCursor = b.stop;
    }
    const { equal_source_lines: equal, source_lines_in_changed_spans: changedSource,
      draft_lines_in_changed_spans: changedDraft } = report.line_tallies;
    if (typeof equal !== 'number' || !Number.isInteger(equal) || equal < 0 ||
        typeof changedSource !== 'number' || !Number.isInteger(changedSource) || changedSource < sourceChanged ||
        typeof changedDraft !== 'number' || !Number.isInteger(changedDraft) || changedDraft < draftChanged ||
        equal + changedSource !== before.rows.length || equal + changedDraft !== after.rows.length ||
        (!report.truncated && (!sameGap(sourceCursor, before.rows.length, draftCursor, after.rows.length) ||
          changedSource !== sourceChanged || changedDraft !== draftChanged))) return null;
    return { regions, draft, reportSha, draftSha, options, truncated: report.truncated,
      lineEndingsChanged: (original.text.startsWith('\ufeff') !== draft.startsWith('\ufeff')) ||
        [...original.text.matchAll(/\r\n|\r|\n/g)].map(match => match[0]).join('|') !==
          [...draft.matchAll(/\r\n|\r|\n/g)].map(match => match[0]).join('|') };
  } catch { return null; }
}

export function buildCleanerApprovalHandoff(original: CleanerOriginal, reportName: string, result: VerifiedReview) {
  if (!safeName(original.name, 'txt') || !safeName(reportName, 'json') || !literalSha(original.sha) ||
      !literalSha(result.reportSha) || !literalSha(result.draftSha) || original.text === result.draft) return null;
  const decision = JSON.stringify({ schema: 'autobookforge.cleaner-draft-decision.v1', decision: 'accept',
    source_sha256: original.sha, report_sha256: result.reportSha, draft_utf8_sha256: result.draftSha }, null, 2);
  const command = "python tools/approve_cleaner_draft.py " + local(original.name) + ' ' + local(reportName) +
    " './abf-cleaner-decision.json' './abf-cleaner-approved.txt'";
  return { decision, command };
}

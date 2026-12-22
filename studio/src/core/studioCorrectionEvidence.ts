export const STUDIO_CORRECTION_REPORT_MAX = 2 * 1024 * 1024;
const DISPLAY_MAX = 50;

type Coverage = { state: 'partial' | 'reported_complete' | 'unknown'; withheld: number | null };
type ReportedEdit = {
  chapter: number | null; title: string | null; start: number; end: number; original: string; replacement: string;
  source: string; category: string;
};
type ChapterEvidence = Coverage & { chapter: number; title: string; count: number | null };
export type StudioCorrectionEvidenceReport = {
  kind: 'pipeline' | 'preview'; title: string; total: number; coverage: Coverage;
  chapters: ChapterEvidence[]; chapterRows: number; edits: ReportedEdit[]; suppliedEdits: number; unshownEdits: number;
  scope: 'decoded_input_before_cleaning' | 'preview_request_text';
};

function record(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value);
}
function count(value: unknown, max = 50_000_000): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 && value <= max;
}
function smallText(value: unknown, max: number): value is string {
  return typeof value === 'string' && value.length <= max && !/[\u0000\ud800-\udfff]/u.test(value);
}
function coverage(input: Record<string, unknown>): Coverage {
  const withheld = count(input.withheld_corrections) ? input.withheld_corrections : null;
  return { withheld, state: input.diff_complete === false || (withheld !== null && withheld > 0) ?
    'partial' : input.diff_complete === true ? 'reported_complete' : 'unknown' };
}

function strictJson(bytes: ArrayBuffer) {
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  const value: unknown = JSON.parse(text);
  const stack: (Set<string> | null)[] = [];
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') stack.push(new Set());
    else if (token[0] === '[') stack.push(null);
    else if (token[0] === '}' || token[0] === ']') stack.pop();
    else if (token[2]) {
      const keys = stack[stack.length - 1], key: string = JSON.parse(token[1]);
      if (!keys || keys.has(key)) throw new Error();
      keys.add(key);
    }
    if (stack.length > 16) throw new Error();
  }
  return value;
}

function reportedEdit(value: unknown, pipeline: boolean): ReportedEdit | null {
  if (!record(value) || !count(value.start) || !count(value.end) || value.end < value.start ||
      !smallText(value.original, 1024) || !smallText(value.replacement, 1024) ||
      [...value.original].length !== value.end - value.start || value.original === value.replacement ||
      !smallText(value.source, 80) || !value.source.trim() || !smallText(value.category, 160) ||
      (pipeline && (!count(value.chapter,100_000) || !smallText(value.chapter_title, 512)))) return null;
  return { chapter: pipeline && count(value.chapter) ? value.chapter : null,
    title: pipeline && smallText(value.chapter_title,512) ? value.chapter_title : null,
    start: value.start, end: value.end, original: value.original, replacement: value.replacement,
    source: value.source, category: value.category };
}

export function readStudioCorrectionEvidence(bytes: ArrayBuffer): StudioCorrectionEvidenceReport | null {
  if (!bytes.byteLength || bytes.byteLength > STUDIO_CORRECTION_REPORT_MAX) return null;
  try {
    const raw = strictJson(bytes);
    if (!record(raw) || !record(raw.summary) || !count(raw.summary.total_corrections) ||
        !count(raw.summary.original_chars) || !Array.isArray(raw.corrections) || !smallText(raw.title, 512) ||
        !record(raw.paired_punctuation_advice)) return null;
    const scope = raw.paired_punctuation_advice.source_basis;
    const pipeline = scope === 'decoded_input_before_cleaning';
    if (!(pipeline ? Array.isArray(raw.chapters) && count(raw.summary.chapter_count,100_000) :
        scope === 'preview_request_text' && count(raw.summary.corrected_chars) && !('chapters' in raw))) return null;
    const chapters: ChapterEvidence[] = [], edits: ReportedEdit[] = [];
    const claims = coverage(raw.summary), chapterIds = new Set<number>(), rowKeys = new Set<string>();
    const chapterRows: unknown[] = pipeline ? raw.chapters as unknown[] : [];
    let chapterPartial = false, unresolvedChapters = false;
    for (const row of chapterRows) {
      if (!record(row) || !count(row.chapter,100_000) || chapterIds.has(row.chapter) || !smallText(row.title,512)) {
        unresolvedChapters = true; continue;
      }
      chapterIds.add(row.chapter);
      const claim = coverage(row);
      chapterPartial ||= claim.state === 'partial';
      if (chapters.length < DISPLAY_MAX) chapters.push({ chapter: row.chapter, title: row.title,
        count: count(row.count) ? row.count : null, ...claim });
    }
    let validRows = 0;
    for (const rawEdit of raw.corrections as unknown[]) {
      const edit = reportedEdit(rawEdit,pipeline);
      if (!edit) continue;
      const key = [edit.chapter,edit.start,edit.end].join(':');
      if (rowKeys.has(key)) continue;
      rowKeys.add(key); validRows++;
      if (edits.length < DISPLAY_MAX) edits.push(edit);
    }
    // Missing or conflicting detail cannot imply overall completeness. No inferred missing count.
    if (chapterPartial) claims.state = 'partial';
    else if (claims.state === 'reported_complete' &&
      (unresolvedChapters || validRows !== raw.corrections.length || raw.summary.total_corrections !== raw.corrections.length))
      claims.state = 'unknown';
    return { kind: pipeline ? 'pipeline' : 'preview', title: raw.title, total: raw.summary.total_corrections,
      coverage: claims, chapters, chapterRows: chapterRows.length, edits, suppliedEdits: raw.corrections.length,
      unshownEdits: raw.corrections.length - edits.length, scope: pipeline ? 'decoded_input_before_cleaning' : 'preview_request_text' };
  } catch { return null; }
}

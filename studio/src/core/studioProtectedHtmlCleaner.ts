import { verifyProductionCleaner, type ProductionCleanerOptions } from './studioProductionCleaner';

export const HTML_CLEAN_LIMITS = { html: 2 * 1024 * 1024, txt: 512 * 1024, sidecar: 128 * 1024,
  report: 256 * 1024, candidate: 1024 * 1024 };
export type HtmlCleanerSlot = keyof typeof HTML_CLEAN_LIMITS;
export type HtmlCleanerFile = { name: string; raw: ArrayBuffer; sha: string };
export const HTML_CLEAN_FLAGS = ['remove_ads', 'normalize_spaces', 'smart_linebreak', 'paragraph_indent'] as const;
const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
const legal = (file: HtmlCleanerFile, extension: RegExp) =>
  /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.[A-Za-z]{2,4}(?![\s\S])/u.test(file.name) &&
  !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(file.name) && extension.test(file.name) &&
  file.sha.length === 64 && /^[a-f0-9]+$/.test(file.sha);
const formats: Record<HtmlCleanerSlot, RegExp> = { html: /\.(?:html|htm)$/i, txt: /\.txt$/i, sidecar: /\.json$/i,
  report: /\.json$/i, candidate: /\.txt$/i };
function object(value: unknown): value is Record<string, unknown> { return value !== null && typeof value === 'object' && !Array.isArray(value); }
function uint(value: unknown): value is number { return typeof value === 'number' && Number.isSafeInteger(value) && value >= 1; }
const text = (raw: ArrayBuffer) => new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(raw);
const json = (raw: ArrayBuffer): unknown => JSON.parse(text(raw));
export async function readHtmlCleanerFile(name: string, raw: ArrayBuffer, slot: HtmlCleanerSlot) {
  if (!formats[slot].test(name) || !raw.byteLength || raw.byteLength > HTML_CLEAN_LIMITS[slot]) return null;
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', raw));
  return { name, raw, sha: Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('') };
}

function pinned(files: readonly HtmlCleanerFile[], command: string) {
  return [
    '& {',
    ...files.map(file => "  if ((Get-FileHash -LiteralPath " + local(file.name) + " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" +
      file.sha + "') { throw 'File bytes differ from the reviewed source.' }"),
    '  ' + command,
    '}',
  ].join('\n');
}
export function buildRawHtmlProjectionCommand(html: HtmlCleanerFile) {
  return legal(html, formats.html) ? pinned([html],
    "python tools/extract_saved_html.py " + local(html.name) + " './abf-html-projected.txt' --protected-rows './abf-html-protected.json'") : null;
}
export function verifyHtmlProjection(html: HtmlCleanerFile, txt: HtmlCleanerFile, sidecar: HtmlCleanerFile) {
  try {
    const descriptor = json(sidecar.raw), projected = text(txt.raw), rows = projected.split(/\r\n|\r|\n/u);
    if (projected.includes('\0') || !object(descriptor) || descriptor.schema !== 'autobookforge.html-protected-rows.v1' ||
        descriptor.html_sha256 !== html.sha || descriptor.txt_sha256 !== txt.sha || descriptor.row_count !== rows.length ||
        !Array.isArray(descriptor.ranges) || descriptor.ranges.length < 1 || descriptor.ranges.length > 4096 || rows.length > 2401) return null;
    const protectedRows: number[] = [];
    let last = 0;
    for (const range of descriptor.ranges) {
      if (!object(range) || !uint(range.start_row) || !uint(range.end_row) || range.start_row <= last ||
          range.end_row < range.start_row || range.end_row > rows.length || !Array.isArray(range.kinds) ||
          range.kinds.length < 1 || range.kinds.length > 2 || new Set(range.kinds).size !== range.kinds.length ||
          range.kinds.some(kind => kind !== 'pre' && kind !== 'code')) return null;
      for (let i = range.start_row; i <= range.end_row; i++) protectedRows.push(i);
      last = range.end_row;
    }
    if (protectedRows.length > 2400) return null;
    return { html, txt, sidecar, projected, rows, protectedRows };
  } catch { return null; }
}
export type HtmlProjection = NonNullable<ReturnType<typeof verifyHtmlProjection>>;

export function buildProtectedHtmlReviewCommand(projection: HtmlProjection, options: ProductionCleanerOptions) {
  const { html, txt, sidecar } = projection;
  if (!legal(html, formats.html) || !legal(txt, formats.txt) || !legal(sidecar, formats.sidecar)) return null;
  const report = sidecar.name.toLowerCase() === 'abf-html-review.json' ? './abf-html-review-new.json' : './abf-html-review.json';
  const candidate = txt.name.toLowerCase() === 'abf-html-preview.txt' ? './abf-html-preview-new.txt' : './abf-html-preview.txt';
  return pinned([html, txt, sidecar], 'python tools/review_saved_html_cleaner.py preview ' +
    [html, txt, sidecar].map(file => local(file.name)).join(' ') + " '" + report + "' '" + candidate + "' --html-sha256 " + html.sha +
    ' --profile ' + (options.remove_ads ? 'with-ad-rules' : 'no-ad-rules') + (options.normalize_spaces ? ' --normalize-spaces' : '') +
    (options.smart_linebreak ? ' --smart-linebreak' : '') + (options.paragraph_indent ? ' --paragraph-indent' : ''));
}

export function verifyProtectedLiteralMapping(rows: readonly string[], protectedRows: readonly number[], draft: string, mapping: readonly unknown[]) {
  if (mapping.length !== protectedRows.length || draft.includes('\r')) return null;
  const targetRows = draft.split('\n');
  let lastSource = -1, lastDraft = -1;
  const mapped: { source: number; draft: number; excerpt: string }[] = [];
  for (const [index, entry] of mapping.entries()) {
    if (!object(entry) || !uint(entry.source_row) || !uint(entry.draft_row) || entry.source_row !== protectedRows[index] ||
        entry.draft_row <= lastDraft || entry.draft_row > targetRows.length ||
        rows[entry.source_row - 1] !== targetRows[entry.draft_row - 1] ||
        (entry.source_row === lastSource + 1 && entry.draft_row !== lastDraft + 1)) return null;
    if (mapped.length < 10) mapped.push({ source: entry.source_row, draft: entry.draft_row,
      excerpt: [...rows[entry.source_row - 1].slice(0, 320)].slice(0, 160).join('') });
    lastSource = entry.source_row; lastDraft = entry.draft_row;
  }
  return mapped;
}

export async function verifyProtectedHtmlReview(projection: HtmlProjection, report: HtmlCleanerFile, candidate: HtmlCleanerFile,
  expected: ProductionCleanerOptions) {
  const { html, txt, sidecar, rows, protectedRows } = projection;
  try {
    const review = json(report.raw), draft = text(candidate.raw);
    if (draft.includes('\r') || !object(review) || review.schema !== 'autobookforge.html-cleaner-review.v1' ||
        review.html_sha256 !== html.sha || review.txt_sha256 !== txt.sha || review.sidecar_sha256 !== sidecar.sha ||
        review.draft_utf8_sha256 !== candidate.sha || review.publication_approved !== false ||
        review.protected_source_rows !== protectedRows.length || !object(review.fidelity) ||
        !Array.isArray(review.fidelity.protected_literal_rows) || review.fidelity.protected_literal_rows.length !== protectedRows.length)
      return null;
    const mapped = verifyProtectedLiteralMapping(rows, protectedRows, draft, review.fidelity.protected_literal_rows);
    if (!mapped) return null;
    const result = await verifyProductionCleaner({ name: txt.name, sha: txt.sha, text: projection.projected },
      new TextEncoder().encode(JSON.stringify(review.fidelity)).buffer, candidate.raw, true);
    if (!result || HTML_CLEAN_FLAGS.some(option => result.options[option] !== expected[option])) return null;
    return { report, candidate, count: protectedRows.length, mapped, truncated: result.truncated,
      regionCount: review.fidelity.changed_span_count as number, regions: result.regions.slice(0, 12).map(row => ({
        ...row, before: [...row.before.slice(0, 480)].slice(0, 240).join(''), after: [...row.after.slice(0, 480)].slice(0, 240).join(''),
      })), lineEndingsChanged: result.lineEndingsChanged };
  } catch { return null; }
}
export type ProtectedHtmlReview = NonNullable<Awaited<ReturnType<typeof verifyProtectedHtmlReview>>>;

export function buildProtectedHtmlApprovalHandoff(projection: HtmlProjection, review: ProtectedHtmlReview) {
  const { html, txt, sidecar } = projection, { report, candidate } = review;
  if (review.truncated || !legal(html, formats.html) || !legal(txt, formats.txt) || !legal(sidecar, formats.sidecar) ||
      !legal(report, formats.report) || !legal(candidate, formats.candidate)) return null;
  const output = [txt.name, candidate.name].some(name => name.toLowerCase() === 'abf-html-accepted-copy.txt') ?
    'abf-html-accepted-copy-new.txt' : 'abf-html-accepted-copy.txt';
  const decision = JSON.stringify({ schema: 'autobookforge.html-cleaner-decision.v1', decision: 'accept', html_sha256: html.sha,
    txt_sha256: txt.sha, review_sha256: report.sha, candidate_sha256: candidate.sha }, null, 2);
  const files = [html, txt, sidecar, report, candidate];
  const command = pinned(files, 'python tools/review_saved_html_cleaner.py accept ' + files.map(file => local(file.name)).join(' ') +
    " './abf-html-decision.json' " + local(output));
  return { decision, command };
}

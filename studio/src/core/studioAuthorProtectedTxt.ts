import { verifyProductionCleaner, type CleanerOriginal, type ProductionCleanerOptions } from './studioProductionCleaner';
import { HTML_CLEAN_FLAGS, verifyProtectedLiteralMapping, type HtmlCleanerFile } from './studioProtectedHtmlCleaner';

export const AUTHOR_PROTECTED_KINDS = ['poetry', 'dialogue', 'script', 'code', 'formula', 'verbatim', 'citation', 'copyright'] as const;
export type AuthorProtectedKind = typeof AUTHOR_PROTECTED_KINDS[number];
export type AuthorProtectedRange = { start_row: number; end_row: number; kind: AuthorProtectedKind };
const PROTECTED_SCOPE = 'autobookforge.author-protected-txt.v1';
const REPORT = 'autobookforge.author-protected-cleaner-review.v1';
const DECISION = 'autobookforge.author-protected-cleaner-decision.v1';
const MAX_LINES = 2400;
const BOM = [0xef, 0xbb, 0xbf];
const hasBom = (bytes: Uint8Array) => BOM.every((value, index) => bytes[index] === value);
function object(value: unknown): value is Record<string, unknown> { return value !== null && typeof value === 'object' && !Array.isArray(value); }
const legal = (name: string, suffix: 'txt' | 'json') =>
  /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.(?:txt|json)(?![\s\S])/iu.test(name) &&
  name.toLowerCase().endsWith('.' + suffix) && !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(name);
const validSha = (value: string) => value.length === 64 && /^[a-f0-9]+$/.test(value);
const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
const encoder = () => new TextEncoder();
const decode = (raw: ArrayBuffer) => new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(raw);
async function sha(raw: ArrayBuffer) {
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', raw));
  return Array.from(digest, byte => byte.toString(16).padStart(2,'0')).join('');
}

export function authorProtectedRows(original: CleanerOriginal) {
  return original.text.replace(/^\ufeff/u, '').split(/\r\n|\r|\n/u);
}

export function prepareAuthorProtectedScope(original: CleanerOriginal, ranges: readonly AuthorProtectedRange[]) {
  if (!legal(original.name, 'txt') || !validSha(original.sha) ||
      !ranges.length || ranges.length > 256 || original.text.includes('\0') ||
      encoder().encode(original.text).byteLength > 512 * 1024) return null;
  const rows = authorProtectedRows(original);
  if (rows.length > MAX_LINES) return null;
  let last = 0;
  const protectedRows: number[] = [];
  for (const range of ranges) {
    if (!AUTHOR_PROTECTED_KINDS.includes(range.kind) || !Number.isInteger(range.start_row) || !Number.isInteger(range.end_row) ||
        range.start_row <= last || range.end_row < range.start_row || range.end_row > rows.length) return null;
    for (let number = range.start_row; number <= range.end_row; number++) protectedRows.push(number);
    last = range.end_row;
  }
  const body = JSON.stringify({ schema: PROTECTED_SCOPE, source_sha256: original.sha, ranges }, null, 2) + '\n';
  return encoder().encode(body).byteLength <= 32 * 1024 ? { body, rows, protectedRows } : null;
}

export async function sealAuthorProtectedScope(original: CleanerOriginal, ranges: readonly AuthorProtectedRange[]) {
  const scope = prepareAuthorProtectedScope(original, ranges);
  if (!scope) return null;
  const projection = original.text.replace(/^\ufeff/u, '');
  const [sourceSha, scopeSha, projectionSha] = await Promise.all([
    sha(encoder().encode(original.text).buffer), sha(encoder().encode(scope.body).buffer), sha(encoder().encode(projection).buffer),
  ]);
  return sourceSha === original.sha ? { ...scope, sourceSha, scopeSha, projectionSha, projection } : null;
}
export type AuthorProtectedScope = NonNullable<Awaited<ReturnType<typeof sealAuthorProtectedScope>>>;

function pinned(files: readonly { name: string; sha: string }[], command: string) {
  return ['& {', ...files.map(file => "  if ((Get-FileHash -LiteralPath " + local(file.name) + " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" +
    file.sha + "') { throw 'Input differs from the exact reviewed bytes.' }"), '  ' + command, '}'].join('\n');
}
const scopeName = 'abf-author-protected-scope.json';
export function authorProtectedPreviewCommand(original: CleanerOriginal, scope: AuthorProtectedScope, options: ProductionCleanerOptions) {
  if (!legal(original.name, 'txt') || scope.sourceSha !== original.sha || !validSha(original.sha) || !validSha(scope.scopeSha)) return null;
  const candidate = original.name.toLowerCase() === 'abf-author-protected-preview.txt' ? 'abf-author-protected-preview-new.txt' :
    'abf-author-protected-preview.txt';
  return pinned([{ name: original.name, sha: original.sha }, { name: scopeName, sha: scope.scopeSha }],
    'python tools/review_author_protected_txt.py preview ' + local(original.name) + ' ' + local(scopeName) +
    " './abf-author-protected-review.json' " + local(candidate) + ' --profile ' + (options.remove_ads ? 'with-ad-rules' : 'no-ad-rules') +
    (options.normalize_spaces ? ' --normalize-spaces' : '') + (options.smart_linebreak ? ' --smart-linebreak' : '') +
    (options.paragraph_indent ? ' --paragraph-indent' : ''));
}

export async function verifyAuthorProtectedReview(original: CleanerOriginal, scope: AuthorProtectedScope, report: HtmlCleanerFile,
  candidate: HtmlCleanerFile, expected: ProductionCleanerOptions) {
  if (scope.sourceSha !== original.sha || !report.raw.byteLength || report.raw.byteLength > 256 * 1024 ||
      !candidate.raw.byteLength || candidate.raw.byteLength > 1024 * 1024) return null;
  try {
    const outer: unknown = JSON.parse(decode(report.raw));
    if (!object(outer) || outer.schema !== REPORT || outer.source_sha256 !== original.sha || outer.scope_sha256 !== scope.scopeSha ||
        outer.projection_sha256 !== scope.projectionSha || outer.candidate_sha256 !== candidate.sha || outer.publication_approved !== false ||
        outer.protected_source_rows !== scope.protectedRows.length || typeof outer.candidate_transport_bom !== 'boolean' ||
        !object(outer.fidelity) || !Array.isArray(outer.fidelity.protected_literal_rows)) return null;
    const raw = new Uint8Array(candidate.raw);
    if (outer.candidate_transport_bom !== hasBom(raw) ||
        (outer.candidate_transport_bom && !hasBom(raw.subarray(3)))) return null;
    const projectedCandidate = outer.candidate_transport_bom ? candidate.raw.slice(3) : candidate.raw;
    const draft = decode(projectedCandidate);
    const mapping = verifyProtectedLiteralMapping(scope.rows, scope.protectedRows, draft, outer.fidelity.protected_literal_rows);
    if (!mapping) return null;
    const verified = await verifyProductionCleaner({ name: original.name, text: scope.projection, sha: scope.projectionSha },
      encoder().encode(JSON.stringify(outer.fidelity)).buffer, projectedCandidate, true);
    if (!verified || verified.draftSha !== outer.draft_utf8_projection_sha256 ||
        HTML_CLEAN_FLAGS.some(option => verified.options[option] !== expected[option])) return null;
    return { report, candidate, count: scope.protectedRows.length, mapped: mapping, truncated: verified.truncated,
      preservedFeff: outer.candidate_transport_bom, regionCount: outer.fidelity.changed_span_count as number,
      regions: verified.regions.slice(0, 12).map(row => ({
        ...row, before: [...row.before.slice(0, 480)].slice(0, 240).join(''), after: [...row.after.slice(0, 480)].slice(0, 240).join(''),
      })), lineEndingsChanged: verified.lineEndingsChanged };
  } catch { return null; }
}
export type AuthorProtectedReview = NonNullable<Awaited<ReturnType<typeof verifyAuthorProtectedReview>>>;

export function authorProtectedApproval(original: CleanerOriginal, scope: AuthorProtectedScope, verified: AuthorProtectedReview) {
  if (verified.truncated || !legal(original.name, 'txt') || !legal(verified.report.name, 'json') ||
      !legal(verified.candidate.name, 'txt') || scope.sourceSha !== original.sha ||
      ![original.sha, scope.scopeSha, verified.report.sha, verified.candidate.sha].every(validSha)) return null;
  const decision = JSON.stringify({ schema: DECISION, decision: 'accept', source_sha256: original.sha, scope_sha256: scope.scopeSha,
    report_sha256: verified.report.sha, candidate_sha256: verified.candidate.sha }, null, 2);
  const output = [original.name, verified.candidate.name].some(name => name.toLowerCase() === 'abf-author-protected-new-copy.txt') ?
    'abf-author-protected-new-copy-2.txt' : 'abf-author-protected-new-copy.txt';
  const files = [{ name: original.name, sha: original.sha }, { name: scopeName, sha: scope.scopeSha },
    verified.report, verified.candidate];
  const command = pinned(files, 'python tools/review_author_protected_txt.py accept ' + files.map(file => local(file.name)).join(' ') +
    " './abf-author-protected-decision.json' " + local(output));
  return { decision, command };
}

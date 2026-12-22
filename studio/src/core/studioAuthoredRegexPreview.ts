import type { CleanerOriginal } from './studioProductionCleaner';

const SOURCE_MAX = 128 * 1024, REQUEST_MAX = 8192, MAX_MATCHES = 64;
const REQUEST_SCHEMA = 'autobookforge.authored-regex-preview-request.v1';
const REPORT_SCHEMA = 'autobookforge.authored-regex-locators.v1';
const OFFSETS = 'zero-based Unicode code points within one-based physical line, end exclusive';
export const REGEX_LOCATOR_REPORT_MAX = 8192;
const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);
const literalSha = (value: string) => value.length === 64 && /^[a-f0-9]+$/.test(value);
const safeTxt = (value: string) => /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.txt(?![\s\S])/iu.test(value) &&
  !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(value);

function physicalRows(original: CleanerOriginal) {
  if (!literalSha(original.sha) || !original.text.length || original.text.includes('\0') ||
      /\r(?!\n)/.test(original.text) || new TextEncoder().encode(original.text).byteLength > SOURCE_MAX) return null;
  const rows = original.text.replace(/^\ufeff/u, '').split('\n').map(row => row.replace(/\r$/u, ''));
  return rows.length <= 12_000 ? rows : null;
}
function readLines(value: string, length: number, max: number) {
  if (value.length > 2048) return null;
  const raw = value.trim() ? value.trim().split(/[,\s，]+/u) : [];
  if (raw.length > max || raw.some(token => !/^[1-9][0-9]{0,4}(?![\s\S])/.test(token))) return null;
  const rows = raw.map(Number);
  return new Set(rows).size === rows.length && rows.every(row => row <= length) ? rows.sort((a, b) => a - b) : null;
}

export function prepareAuthoredRegexRequest(original: CleanerOriginal, pattern: string, allowed: string, protectedRows: string) {
  const rows = physicalRows(original);
  if (!rows || !pattern.length || [...pattern].length > 200 || /[\p{Cc}\p{Cf}\p{Cs}\p{Zl}\p{Zp}]/u.test(pattern)) return null;
  const allowed_lines = readLines(allowed, rows.length, 32), protected_lines = readLines(protectedRows, rows.length, 256);
  if (!allowed_lines?.length || !protected_lines) return null;
  const json = JSON.stringify({
    schema: REQUEST_SCHEMA, origin: 'user-authored-local', source_sha256: original.sha, pattern, allowed_lines, protected_lines,
  }, null, 2) + '\n';
  return new TextEncoder().encode(json).byteLength <= REQUEST_MAX ? { json, rows, allowed_lines, protected_lines } : null;
}
export type AuthoredRegexRequest = NonNullable<ReturnType<typeof prepareAuthoredRegexRequest>>;

export async function hashAuthoredRegexRequest(json: string) {
  const bytes = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', new TextEncoder().encode(json)));
  return Array.from(bytes, value => value.toString(16).padStart(2, '0')).join('');
}

export function buildAuthoredRegexCommand(original: CleanerOriginal, requestSha: string) {
  if (!safeTxt(original.name) || !literalSha(original.sha) || !literalSha(requestSha)) return null;
  return [
    '& {',
    "  $source = './" + original.name.replace(/'/g, "''") + "'",
    "  $request = './abf-regex-request.json'",
    "  if ((Get-FileHash -LiteralPath $source -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" + original.sha +
      "') { throw 'Source does not match the reviewed bytes.' }",
    "  if ((Get-FileHash -LiteralPath $request -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" + requestSha +
      "') { throw 'Regex request does not match the reviewed bytes.' }",
    "  python tools/preview_authored_cleanup_regex.py $source $request './abf-regex-locators.json'",
    '}',
  ].join('\n');
}

export function verifyAuthoredRegexReport(original: CleanerOriginal, request: AuthoredRegexRequest, requestSha: string, raw: ArrayBuffer) {
  if (!literalSha(requestSha) || !raw.byteLength || raw.byteLength > REGEX_LOCATOR_REPORT_MAX) return null;
  try {
    const payload: unknown = JSON.parse(new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(raw));
    if (!isObject(payload) || payload.schema !== REPORT_SCHEMA || payload.source_sha256 !== original.sha ||
        payload.request_sha256 !== requestSha || payload.offsets !== OFFSETS || payload.source_edited !== false ||
        payload.replacement_performed !== false || payload.activated !== 0 || typeof payload.truncated !== 'boolean' ||
        !Array.isArray(payload.skipped_lines) || !Array.isArray(payload.locators) ||
        (payload.state !== 'checked' && payload.state !== 'no-eligible-lines') ||
        payload.locators.length > MAX_MATCHES || (payload.truncated && payload.locators.length !== MAX_MATCHES)) return null;
    const allowed = new Set(request.allowed_lines), protectedLines = new Set(request.protected_lines);
    const firstNonempty = request.rows.findIndex(row => row.trim() !== '') + 1;
    if (firstNonempty > 0) protectedLines.add(firstNonempty);
    const skipped = new Set<number>();
    let lastSkip = 0;
    for (const n of payload.skipped_lines) {
      if (typeof n !== 'number' || !Number.isInteger(n) || n <= lastSkip || !allowed.has(n)) return null;
      lastSkip = n; skipped.add(n);
    }
    if ([...protectedLines].some(n => allowed.has(n) && !skipped.has(n))) return null;
    if (payload.state === 'no-eligible-lines' ? skipped.size !== allowed.size || payload.locators.length || payload.truncated :
        skipped.size >= allowed.size) return null;

    let previousLine = 0, previousEnd = 0;
    const locators: { line: number; start: number; end: number; before: string; excerpt: string; after: string }[] = [];
    for (const locator of payload.locators) {
      if (!Array.isArray(locator) || locator.length !== 3) return null;
      const [line, start, end] = locator as unknown[];
      if (typeof line !== 'number' || typeof start !== 'number' || typeof end !== 'number' ||
          !Number.isInteger(line) || !Number.isInteger(start) || !Number.isInteger(end) ||
          !allowed.has(line) || skipped.has(line) || line < previousLine || start < 0 || end <= start ||
          (line === previousLine && start < previousEnd)) return null;
      const chars = [...request.rows[line - 1]];
      if (chars.length > 512 || end > chars.length) return null;
      locators.push({ line, start, end, before: chars.slice(0, start).join(''), excerpt: chars.slice(start, end).join(''),
        after: chars.slice(end).join('') });
      previousLine = line; previousEnd = end;
    }
    return { locators, skipped: [...skipped], truncated: payload.truncated };
  } catch { return null; }
}

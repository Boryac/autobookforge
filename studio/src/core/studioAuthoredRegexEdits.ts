import type { verifyAuthoredRegexReport } from './studioAuthoredRegexPreview';
import type { CleanerOriginal } from './studioProductionCleaner';

const SELECTION = 'autobookforge.authored-regex-edit-selection.v1';
const PROPOSAL = 'autobookforge.authored-regex-edit-proposal.v1';
const DECISION = 'autobookforge.authored-regex-edit-decision.v1';
const SOURCE_MAX = 128 * 1024, SELECT_MAX = 16 * 1024;
export const REGEX_EDIT_PROPOSAL_MAX = 32 * 1024;
export type VerifiedLocatorReport = NonNullable<ReturnType<typeof verifyAuthoredRegexReport>>;
export type RegexEditInput = { operation: 'replace' | 'delete' | ''; replacement: string };
type Edit = { line: number; start: number; end: number; operation: 'replace' | 'delete'; replacement: string; before: string };
type Pins = { source_sha256: string; request_sha256: string; locator_sha256: string };
const isRecord = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);
const literalSha = (value: string) => value.length === 64 && /^[a-f0-9]+$/.test(value);
const allowedTxt = (value: string) => /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.txt(?![\s\S])/iu.test(value) &&
  !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(value);
const invalidReplacement = /[\p{Cc}\p{Cf}\p{Cs}\p{Zl}\p{Zp}]/u;
export const regexLocatorId = (line: number, start: number, end: number) => line + ':' + start + ':' + end;

export async function hashRegexEditBytes(bytes: ArrayBuffer) {
  const result = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
  return Array.from(result, value => value.toString(16).padStart(2, '0')).join('');
}

export function prepareAuthoredRegexEdits(original: CleanerOriginal, requestSha: string, locatorSha: string,
  report: VerifiedLocatorReport, input: Readonly<Record<string, RegexEditInput>>) {
  if (report.truncated || ![original.sha, requestSha, locatorSha].every(literalSha)) return null;
  const entries = Object.entries(input);
  if (!entries.length || entries.length > 8) return null;
  const available = new Map(report.locators.map(item => [regexLocatorId(item.line, item.start, item.end), item]));
  const changes: Edit[] = [];
  for (const [id, author] of entries) {
    const locator = available.get(id);
    if (!locator || (author.operation !== 'replace' && author.operation !== 'delete')) return null;
    const replacement = author.operation === 'delete' ? '' : author.replacement;
    if (author.operation === 'replace' && (!replacement.trim() || [...replacement].length > 256 ||
        invalidReplacement.test(replacement) || locator.excerpt === replacement)) return null;
    changes.push({ line: locator.line, start: locator.start, end: locator.end, operation: author.operation,
      replacement, before: locator.excerpt });
  }
  changes.sort((a,b) => a.line - b.line || a.start - b.start);
  const pins: Pins = { source_sha256: original.sha, request_sha256: requestSha, locator_sha256: locatorSha };
  const raw = JSON.stringify({ schema: SELECTION, ...pins,
    edits: changes.map(({ line, start, end, operation, replacement }) => ({ line, start, end, operation, replacement })) }, null, 2) + '\n';
  const encoder = new TextEncoder();
  if (encoder.encode(raw).byteLength > SELECT_MAX) return null;

  const bom = original.text.startsWith('\ufeff') ? '\ufeff' : '';
  const physical = original.text.slice(bom.length).split('\n');
  const grouped = new Map<number, Edit[]>();
  for (const item of changes) grouped.set(item.line, [...(grouped.get(item.line) ?? []), item]);
  for (const [line, edits] of grouped) {
    const rawLine = physical[line - 1];
    if (rawLine === undefined) return null;
    const ending = rawLine.endsWith('\r') ? '\r' : '';
    const points = [...(ending ? rawLine.slice(0, -1) : rawLine)];
    let cursor = 0;
    const parts: string[] = [];
    for (const item of edits) {
      if (item.start < cursor || item.end > points.length || points.slice(item.start, item.end).join('') !== item.before) return null;
      parts.push(points.slice(cursor, item.start).join(''), item.replacement);
      cursor = item.end;
    }
    const after = parts.join('') + points.slice(cursor).join('');
    if ([...after].length > 512) return null;
    physical[line - 1] = after + ending;
  }
  const candidate = bom + physical.join('\n');
  if (candidate === original.text || encoder.encode(candidate).byteLength > SOURCE_MAX) return null;
  return { raw, changes, pins, candidate };
}
export type AuthoredRegexEditSelection = NonNullable<ReturnType<typeof prepareAuthoredRegexEdits>>;

export async function verifyRegexEditProposal(selection: AuthoredRegexEditSelection, selectionSha: string, bytes: ArrayBuffer) {
  if (!literalSha(selectionSha) || !bytes.byteLength || bytes.byteLength > REGEX_EDIT_PROPOSAL_MAX) return null;
  try {
    const proposal: unknown = JSON.parse(new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes));
    if (!isRecord(proposal) || proposal.schema !== PROPOSAL || proposal.source_edited !== false || proposal.activated !== 0 ||
        proposal.publication_approved !== false || proposal.selection_sha256 !== selectionSha ||
        Object.entries(selection.pins).some(([key, value]) => proposal[key] !== value) ||
        !Array.isArray(proposal.edits) || proposal.edits.length !== selection.changes.length) return null;
    const fields = ['line', 'start', 'end', 'operation', 'replacement', 'before'] as const;
    if (!proposal.edits.every((edit: unknown, index: number) => isRecord(edit) && Object.keys(edit).length === fields.length &&
      fields.every(field => edit[field] === selection.changes[index][field]))) return null;
    const [outputSha, proposalSha] = await Promise.all([
      hashRegexEditBytes(new TextEncoder().encode(selection.candidate).buffer), hashRegexEditBytes(bytes),
    ]);
    if (proposal.output_sha256 !== outputSha) return null;
    return { proposalSha, outputSha };
  } catch { return null; }
}
export type VerifiedRegexEditProposal = NonNullable<Awaited<ReturnType<typeof verifyRegexEditProposal>>>;

export function regexEditDecision(proposal: VerifiedRegexEditProposal) {
  return JSON.stringify({ schema: DECISION, decision: 'accept', proposal_sha256: proposal.proposalSha,
    output_sha256: proposal.outputSha }, null, 2) + '\n';
}

export function buildRegexEditCommand(original: CleanerOriginal, pins: Pins, selectionSha: string, proposal?: VerifiedRegexEditProposal) {
  if (!allowedTxt(original.name) || pins.source_sha256 !== original.sha ||
      ![...Object.values(pins), selectionSha, ...(proposal ? [proposal.proposalSha, proposal.outputSha] : [])].every(literalSha)) return null;
  const hashes: [string, string][] = [
    ['$src', pins.source_sha256], ["'./abf-regex-request.json'", pins.request_sha256],
    ["'./abf-regex-locators.json'", pins.locator_sha256], ["'./abf-regex-selection.json'", selectionSha],
  ];
  if (proposal) hashes.push(["'./abf-regex-proposal.json'", proposal.proposalSha]);
  const args = "$src './abf-regex-request.json' './abf-regex-locators.json' './abf-regex-selection.json'";
  const fresh = original.name.toLowerCase() === 'abf-regex-approved-copy.txt' ? 'abf-regex-reviewed-copy.txt' : 'abf-regex-approved-copy.txt';
  return [
    '& {',
    "  $src = './" + original.name.replace(/'/g, "''") + "'",
    ...hashes.map(([file, digest]) => "  if ((Get-FileHash -LiteralPath " + file + " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" +
      digest + "') { throw 'File bytes differ from the reviewed selection.' }"),
    '  python tools/review_authored_regex_edits.py ' +
      (proposal ? "apply " + args + " './abf-regex-proposal.json' './abf-regex-decision.json' './" + fresh + "'" :
        "propose " + args + " './abf-regex-proposal.json'"),
    '}',
  ].join('\n');
}

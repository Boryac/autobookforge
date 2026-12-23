export const CLEANING_TXT_MAX = 256 * 1024;
const MAX_LINES = 10_000, MAX_FINDINGS = 128;
export const CLEANING_PROFILES = ['conservative', 'standard', 'deep', 'custom'] as const;
export type CleaningProfile = typeof CLEANING_PROFILES[number];
export const CLEANING_RULES = ['nav-exact', 'nav-expanded', 'ascii-reflow'] as const;
export type CleaningRule = typeof CLEANING_RULES[number];
const presets: Record<Exclude<CleaningProfile, 'custom'>, readonly CleaningRule[]> = {
  conservative: ['nav-exact'], standard: ['nav-exact', 'nav-expanded'], deep: CLEANING_RULES,
};
export function parseCleaningProtection(input: string): string[] | null {
  const lines = input.split('\n').map(line => line.trim()).filter(Boolean);
  return lines.length <= 20 && lines.every(line => line.length <= 120 && !/[\x00-\x1f\x7f]/.test(line))
    ? [...new Set(lines)] : null;
}
export type CleaningEdit = { id: number; first: number; last: number; start: number; end: number; before: string; after: string;
  kind: 'navigation' | 'reflow'; rule: CleaningRule };
type SourceLine = { body: string; eol: string; start: number; end: number };

// Exact complete lines only, with all three controls present in their authored order.
const strictNav = /^(?:上一章[ \t]*\|[ \t]*目录[ \t]*\|[ \t]*下一章|previous chapter[ \t]*\|[ \t]*table of contents[ \t]*\|[ \t]*next chapter)(?![\s\S])/iu;
const additionalNav = /^(?:(?:【上一章】[ \t]+【目录】[ \t]+【下一章】|\[上一章\][ \t]+\[目录\][ \t]+\[下一章\])|上一页[ \t]*[|｜→][ \t]*返回目录[ \t]*[|｜→][ \t]*下一页)(?![\s\S])/u;

function sourceLines(text: string): SourceLine[] {
  const rows: SourceLine[] = [];
  const lineEnd = /\r\n|\r|\n/g;
  let offset = 0;
  for (const match of text.matchAll(lineEnd)) {
    const end = match.index + match[0].length;
    rows.push({ body: text.slice(offset, match.index), eol: match[0], start: offset, end });
    offset = end;
    if (rows.length > MAX_LINES) break;
  }
  if (offset < text.length) rows.push({ body: text.slice(offset), eol: '', start: offset, end: text.length });
  return rows;
}

export function decodeStudioCleaningSource(raw: ArrayBuffer) {
  if (!raw.byteLength || raw.byteLength > CLEANING_TXT_MAX) return null;
  try {
    const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(raw);
    return !text || text.includes('\0') || sourceLines(text).length > MAX_LINES ? null : text;
  } catch { return null; }
}

function canReflow(left: string, right: string) {
  // No whitespace stripping, dehyphenation, punctuation edits or cross-blank joins.
  return left.length >= 60 && left.length <= 180 && right.length >= 15 && right.length <= 180 &&
    /^[A-Za-z][a-zA-Z0-9 ,;:'".!?()-]*[A-Za-z0-9,]$/.test(left) &&
    /^[a-z][a-zA-Z0-9 ,;:'".!?()-]*[A-Za-z0-9.!?]$/.test(right) &&
    left.includes(' ') && right.includes(' ') &&
    !/^(?:chapter|section|book|appendix|figure|table)\b/i.test(left) &&
    !/^[A-Z ]+$/.test(left);
}

// Match the native literal-block scope: no semantic classification or rewriting.
function protectedStructureRows(text: string, lines: readonly SourceLine[]) {
  const protectedRows = new Uint8Array(lines.length);
  const fencePattern = /^ {0,3}(\x60{3,}|~{3,})(.*)$/s;
  const rowBody = (index: number) => index === 0 ? lines[index].body.replace(/^\uFEFF/, '') : lines[index].body;
  let fence = '', tableStart = -1, tableSeparator = false;
  function flushTable(end: number) {
    if (tableStart >= 0 && tableSeparator) protectedRows.fill(1, tableStart, end);
    tableStart = -1;
    tableSeparator = false;
  }
  for (let index = 0; index < lines.length; index++) {
    const body = rowBody(index);
    const marker = fencePattern.exec(body);
    if (fence) {
      protectedRows[index] = 1;
      if (marker && marker[1][0] === fence[0] && marker[1].length >= fence.length && /^[ \t]*(?![\s\S])/.test(marker[2])) fence = '';
    } else if (marker && (marker[1][0] !== '\x60' || !marker[2].includes('\x60'))) {
      flushTable(index);
      fence = marker[1];
      protectedRows[index] = 1;
    } else if (body.includes('|')) {
      if (tableStart < 0) tableStart = index;
      const compact = body.replace(/\p{White_Space}/gu, '');
      tableSeparator ||= /^[|:\-+]+$/.test(compact) && compact.includes('-');
    } else flushTable(index);
  }
  flushTable(lines.length);

  if (!text.includes('\\[') || !text.includes('\\]')) return protectedRows;
  const maxMathRows = 64, maxMathBytes = 16 * 1024;
  const encoder = new TextEncoder();
  let start = -1, content = false;
  for (let index = 0; index < lines.length; index++) {
    if (protectedRows[index]) { start = -1; continue; }
    // UTF-16 unit count is a lower bound for UTF-8 bytes. Bound the candidate
    // before encoding, and use the exact byte count only at its trial close.
    if (start >= 0 && (index - start >= maxMathRows || lines[index].end - lines[start].start > maxMathBytes)) start = -1;
    const body = rowBody(index);
    if (/^ {0,3}\\\[[ \t]*(?![\s\S])/.test(body)) {
      start = index;
      content = false;
    } else if (/^ {0,3}\\\][ \t]*(?![\s\S])/.test(body)) {
      if (start >= 0 && content && encoder.encode(text.slice(lines[start].start, lines[index].end)).byteLength <= maxMathBytes) {
        protectedRows.fill(1, start, index + 1);
      }
      start = -1;
    } else if (start >= 0 && body.trim()) content = true;
  }
  return protectedRows;
}

export function previewStudioCleaning(text: string, mode: CleaningProfile,
  config: { custom?: readonly CleaningRule[]; protection?: readonly string[] } = {}) {
  if (text.length > CLEANING_TXT_MAX) return { edits: [] as CleaningEdit[], limited: true };
  const rules = mode === 'custom' ? config.custom ?? [] : presets[mode];
  const protectedLine = (body: string) => config.protection?.some(term => term && body.includes(term));
  const lines = sourceLines(text);
  if (lines.length > MAX_LINES) return { edits: [] as CleaningEdit[], limited: true };
  const protectedRows = protectedStructureRows(text, lines);
  const edits: CleaningEdit[] = [];
  let limited = false;
  function add(index: number, last: number, start: number, after: string, kind: CleaningEdit['kind'], rule: CleaningRule) {
    if (edits.length >= MAX_FINDINGS) { limited = true; return; }
    const end = lines[last].end;
    edits.push({ id: start, first: index + 1, last: last + 1, start, end, before: text.slice(start, end), after, kind, rule });
  }
  for (let index = 0; index < lines.length; index++) {
    const row = lines[index], bom = index === 0 && row.body.startsWith('\ufeff');
    const body = bom ? row.body.slice(1) : row.body;
    if (protectedRows[index] || protectedLine(body)) continue;
    if (rules.includes('nav-exact') && strictNav.test(body)) {
      add(index, index, row.start + Number(bom), '', 'navigation', 'nav-exact');
    } else if (rules.includes('nav-expanded') && additionalNav.test(body)) {
      add(index, index, row.start + Number(bom), '', 'navigation', 'nav-expanded');
    } else if (rules.includes('ascii-reflow') && index + 1 < lines.length &&
        !protectedRows[index + 1] && !protectedLine(lines[index + 1].body) && canReflow(body, lines[index + 1].body)) {
      const following = lines[index + 1];
      add(index, index + 1, row.start + Number(bom), body + ' ' + following.body + following.eol, 'reflow', 'ascii-reflow');
      index++;
    }
  }
  return { edits, limited };
}

export function applyStudioCleaning(text: string, edits: readonly CleaningEdit[], accepted: ReadonlySet<number>): string | null {
  if (accepted.size === 0) return text;
  const parts: string[] = [];
  let offset = 0, count = 0;
  for (const edit of edits) {
    if (!accepted.has(edit.id)) continue;
    if (edit.start < offset || text.slice(edit.start, edit.end) !== edit.before) return null;
    parts.push(text.slice(offset, edit.start), edit.after);
    offset = edit.end;
    count++;
  }
  return count === accepted.size ? parts.join('') + text.slice(offset) : null;
}

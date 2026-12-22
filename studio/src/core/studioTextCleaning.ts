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

export function previewStudioCleaning(text: string, mode: CleaningProfile,
  config: { custom?: readonly CleaningRule[]; protection?: readonly string[] } = {}) {
  const rules = mode === 'custom' ? config.custom ?? [] : presets[mode];
  const protectedLine = (body: string) => config.protection?.some(term => term && body.includes(term));
  const lines = sourceLines(text);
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
    if (protectedLine(body)) continue;
    if (rules.includes('nav-exact') && strictNav.test(body)) {
      add(index, index, row.start + Number(bom), '', 'navigation', 'nav-exact');
    } else if (rules.includes('nav-expanded') && additionalNav.test(body)) {
      add(index, index, row.start + Number(bom), '', 'navigation', 'nav-expanded');
    } else if (rules.includes('ascii-reflow') && index + 1 < lines.length &&
        !protectedLine(lines[index + 1].body) && canReflow(body, lines[index + 1].body)) {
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

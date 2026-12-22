import type { BookAst, ChapterDto } from '../types';
import { MAX_SYSTEM_PANEL_BYTES } from './authoredSystemPanelManifest';
import { validAuthoredManifestLine as line } from './authoredSidenoteManifest';

export const COMPOSITION_CHILD_LIMITS = {
  chat: 16, epigraph: 8, interview: 24, letter: 24, 'self-check': 16,
  sidenote: 16, timeline: 16, verse: 16, procedure: 16, 'reference-table': 16, 'system-panel': MAX_SYSTEM_PANEL_BYTES / 1024,
} as const;
export type CompositionKind = keyof typeof COMPOSITION_CHILD_LIMITS;
export type StudioCompositionSelection = {
  kind: CompositionKind; name: string; index: number; bytes: number; rows: string[]; chapterTitle?: string;
  chatSides?: ('left' | 'right')[];
};
export type StoredCompositionSelection = StudioCompositionSelection & { chapter: ChapterDto; sha256?: string };

export const MAX_COMPOSITION_PLACEMENTS = 12;
export type CompositionVersion = 'v1' | 'v2';
export const MAX_COMPOSITION_TXT_BYTES = 2 * 1024 * 1024;
const V2_PAIRS: ReadonlyArray<readonly [CompositionKind, CompositionKind]> = [
  ['epigraph', 'verse'], ['chat', 'sidenote'], ['procedure', 'reference-table'], ['interview', 'sidenote'],
];
export const COMPOSITION_V2_PAIRS = V2_PAIRS;

export function compositionPairAllowed(a: CompositionKind, b: CompositionKind) {
  return V2_PAIRS.some(([left, right]) => (a === left && b === right) || (a === right && b === left));
}

const MAX_CHILD_TOTAL = 192 * 1024;
const devices = /^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])$/i;

export function validCompositionChildName(name: string) {
  return /^[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.json(?![\s\S])/.test(name) &&
    name.toLowerCase() !== 'design.json' && !devices.test(name.slice(0, -5));
}

function exactRecord(input: unknown, keys: readonly string[]): input is Record<string, unknown> {
  return typeof input === 'object' && input !== null && !Array.isArray(input) &&
    Object.keys(input).length === keys.length &&
    keys.every(key => Object.prototype.hasOwnProperty.call(input, key));
}

function boundedLine(value: unknown, max: number): value is string {
  return typeof value === 'string' && value.length <= max * 2 && line(value, max);
}

function boundedRows(value: unknown, min: number, max: number, chars: number): value is string[] {
  return Array.isArray(value) && value.length >= min && value.length <= max &&
    value.every(row => boundedLine(row, chars));
}

function uniqueJson(text: string): unknown {
  const data: unknown = JSON.parse(text);
  const objects: (Set<string> | null)[] = [];
  // Syntax is validated first. Compare decoded keys, including Unicode escapes.
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') objects.push(new Set());
    else if (token[0] === '[') objects.push(null);
    else if (token[0] === '}' || token[0] === ']') objects.pop();
    else if (token[2]) {
      const keys = objects[objects.length - 1];
      const key: string = JSON.parse(token[1]);
      if (!keys || keys.has(key)) throw new Error('Repeated field');
      keys.add(key);
      if (objects.length === 1 && key === 'chapter_index' &&
          !/^\s*-?(?:0|[1-9]\d*)(?=[\s,}])/.test(text.slice(token.index! + token[0].length)))
        throw new Error('Chapter index requires an integer JSON literal');
    }
    if (objects.length > 5) throw new Error('Too many levels');
  }
  return data;
}

function extractRows(kind: CompositionKind, data: unknown): string[] | null {
  switch (kind) {
    case 'sidenote':
      return exactRecord(data, ['chapter_index', 'paragraph', 'note']) && boundedLine(data.paragraph, 800) &&
        boundedLine(data.note, 420) && data.paragraph !== data.note ? [data.paragraph, data.note] : null;
    case 'letter':
      return exactRecord(data, ['chapter_index', 'date', 'salutation', 'paragraphs', 'signoff']) &&
        boundedLine(data.date, 100) && boundedLine(data.salutation, 160) && boundedRows(data.paragraphs, 1, 4, 850) &&
        boundedLine(data.signoff, 160) ? [data.date, data.salutation, ...data.paragraphs, data.signoff] : null;
    case 'self-check':
      return exactRecord(data, ['chapter_index', 'question', 'options', 'answer', 'explanation']) &&
        boundedLine(data.question, 320) && boundedRows(data.options, 2, 6, 240) &&
        new Set(data.options).size === data.options.length && boundedLine(data.answer, 240) &&
        data.options.includes(data.answer) && boundedLine(data.explanation, 500) ?
        [data.question, ...data.options, data.answer, data.explanation] : null;
    case 'epigraph':
      return exactRecord(data, ['chapter_index', 'quote', 'attribution']) && boundedLine(data.quote, 640) &&
        boundedLine(data.attribution, 160) && data.quote !== data.attribution ? [data.quote, data.attribution] : null;
    case 'verse': {
      if (!exactRecord(data, ['chapter_index', 'stanzas']) || !Array.isArray(data.stanzas) ||
          data.stanzas.length < 1 || data.stanzas.length > 8 ||
          !data.stanzas.every(row => boundedRows(row, 1, 8, 1024))) return null;
      const rows = data.stanzas.flat();
      return rows.length >= 2 ? rows : null;
    }
    case 'chat': {
      if (!exactRecord(data, ['chapter_index', 'turns']) || !Array.isArray(data.turns) ||
          data.turns.length < 2 || data.turns.length > 8) return null;
      const rows: string[] = [];
      for (const turn of data.turns as unknown[]) {
        if (!exactRecord(turn, ['speaker', 'message', 'side']) || !boundedLine(turn.speaker, 48) ||
            !boundedLine(turn.message, 640) || (turn.side !== 'left' && turn.side !== 'right')) return null;
        rows.push(turn.speaker, turn.message);
      }
      return rows;
    }
    case 'timeline': {
      if (!exactRecord(data, ['chapter_index', 'title', 'events']) || !boundedLine(data.title, 120) ||
          !Array.isArray(data.events) || data.events.length < 2 || data.events.length > 8) return null;
      const rows = [data.title];
      for (const entry of data.events as unknown[]) {
        if (!exactRecord(entry, ['date_label', 'event']) || !boundedLine(entry.date_label, 64) ||
            !boundedLine(entry.event, 320)) return null;
        rows.push(entry.date_label, entry.event);
      }
      return rows;
    }
    case 'procedure': {
      const keys = ['chapter_index', 'title', 'preparation', 'steps', 'verification'];
      const withCaution = exactRecord(data, [...keys, 'caution']);
      if (!(withCaution || exactRecord(data, keys)) || !boundedLine(data.title, 120) ||
          !boundedRows(data.preparation, 0, 2, 320) || !boundedRows(data.steps, 2, 8, 320) ||
          !boundedLine(data.verification, 320)) return null;
      const rows = [data.title, ...data.preparation, ...data.steps, data.verification];
      if (withCaution) {
        if (!boundedLine(data.caution, 320)) return null;
        rows.push(data.caution);
      }
      return rows;
    }
    case 'reference-table': {
      const cells = (value: unknown, max: number): value is string[] =>
        boundedRows(value, 2, 2, max) && !value.some(cell => cell.includes('|'));
      if (!exactRecord(data, ['chapter_index', 'caption', 'header', 'rows']) ||
          !boundedLine(data.caption, 120) || data.caption.includes('|') || !cells(data.header, 64) ||
          !Array.isArray(data.rows) || data.rows.length < 1 || data.rows.length > 8 ||
          !data.rows.every(row => cells(row, 160))) return null;
      return [data.caption, data.header.join(' | '), ...data.rows.map(row => row.join(' | '))];
    }
    case 'system-panel':
      return exactRecord(data, ['chapter_index', 'chapter_title', 'title', 'rows']) && boundedLine(data.chapter_title, 90) &&
        boundedLine(data.title, 100) && boundedRows(data.rows, 1, 8, 320) ? [data.title, ...data.rows] : null;
    case 'interview': {
      if (!exactRecord(data, ['chapter_index', 'exchanges']) || !Array.isArray(data.exchanges) ||
          data.exchanges.length < 2 || data.exchanges.length > 4) return null;
      const rows: string[] = [], questions = new Set<string>();
      for (const entry of data.exchanges as unknown[]) {
        if (!exactRecord(entry, ['question', 'answer']) || !boundedLine(entry.question, 360) ||
            !boundedRows(entry.answer, 1, 3, 800) || questions.has(entry.question)) return null;
        questions.add(entry.question); rows.push(entry.question, ...entry.answer);
      }
      return rows;
    }
  }
}

export function parseCompositionChild(kind: CompositionKind, name: string, bytes: ArrayBuffer): StudioCompositionSelection | null {
  if (!validCompositionChildName(name) || bytes.byteLength === 0 || bytes.byteLength > COMPOSITION_CHILD_LIMITS[kind] * 1024) return null;
  try {
    const data = uniqueJson(new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes));
    const rows = extractRows(kind, data);
    if (!rows || typeof data !== 'object' || data === null || !('chapter_index' in data) ||
        typeof data.chapter_index !== 'number' || !Number.isSafeInteger(data.chapter_index) || data.chapter_index < 0) return null;
    const chapterTitle = kind === 'system-panel' && 'chapter_title' in data && typeof data.chapter_title === 'string' ?
      data.chapter_title : undefined;
    const chatSides = kind === 'chat' && 'turns' in data && Array.isArray(data.turns)
      ? data.turns.map((turn: { side: 'left' | 'right' }) => turn.side) : undefined;
    return { kind, name, index: data.chapter_index, bytes: bytes.byteLength, rows,
      ...(chapterTitle ? { chapterTitle } : {}), ...(chatSides ? { chatSides } : {}) };
  } catch {
    return null;
  }
}

export function compositionDraftRows(source: BookAst): string[][] | null {
  if (source.source_kind !== 'txt' || source.chapters.length < 1 || source.chapters.length > 200 ||
      new Set(source.chapters.map(ch => ch.id)).size !== source.chapters.length ||
      new Set(source.chapters.map(ch => ch.title)).size !== source.chapters.length) return null;
  const all: string[][] = [];
  let total = 0, length = 0;
  for (const chapter of source.chapters) {
    if (!chapter.id.trim() || !boundedLine(chapter.title, 90)) return null;
    const first = chapter.blocks[0];
    const start = first?.kind === 'heading' && first.text === chapter.title ? 1 : 0;
    const rows: string[] = [];
    for (let i = start; i < chapter.blocks.length; i++) {
      const block = chapter.blocks[i];
      length += block.text.length;
      if (++total > 10_000 || length > 2 * 1024 * 1024 || block.kind !== 'paragraph' ||
          !boundedLine(block.text, 128 * 1024)) return null;
      rows.push(block.text);
    }
    if (!rows.length) return null;
    all.push(rows);
  }
  return all;
}

export function childMatchesChapter(chapters: readonly string[][], selection: StudioCompositionSelection, index: number, selectedChapter?: ChapterDto): boolean {
  if (selection.index !== index || index < 0 || index >= chapters.length) return false;
  if (selection.kind === 'system-panel' && (!selectedChapter || selectedChapter.title !== selection.chapterTitle ||
      selectedChapter.blocks[0]?.kind !== 'heading' || selectedChapter.blocks[0].text !== selection.chapterTitle)) return false;
  let found = false;
  const expected = selection.rows;
  for (const [chapterIndex, rows] of chapters.entries()) {
    for (let offset = 0; offset <= rows.length - expected.length; offset++) {
      if (!expected.every((value, i) => value === rows[offset + i])) continue;
      if (found || chapterIndex !== index || (selection.kind === 'epigraph' && (offset !== 0 || rows.length < 3))) return false;
      found = true;
    }
  }
  return found;
}

type Span = { start: number; end: number };

export function locateCompositionRawSpan(rawRows: readonly string[], selection: StudioCompositionSelection): Span | null {
  let span: Span | null = null;
  for (let offset = 0; offset <= rawRows.length - selection.rows.length; offset++) {
    if (!selection.rows.every((row, i) => row === rawRows[offset + i])) continue;
    if (span) return null;
    span = { start: offset, end: offset + selection.rows.length }; // exclusive
  }
  return span;
}

function exactCompositionRawRows(source: BookAst, chapters: readonly string[][], rawRows: readonly string[]): boolean {
  if (source.chapters.length !== chapters.length) return false;
  let offset = 0;
  for (const [index, chapter] of source.chapters.entries()) {
    if (chapter.blocks[0]?.kind === 'heading' && chapter.blocks[0].text === chapter.title && rawRows[offset++] !== chapter.title)
      return false;
    for (const row of chapters[index]) {
      if (row !== rawRows[offset++]) return false;
    }
  }
  return offset === rawRows.length;
}

export function verifyCompositionOriginal(source: BookAst, chapters: readonly string[][], raw: ArrayBuffer): string[] | null {
  if (!raw.byteLength || raw.byteLength > MAX_COMPOSITION_TXT_BYTES) return null;
  try {
    const text = new TextDecoder('utf-8', { fatal: true }).decode(raw);
    const rawRows = text.split(/\r?\n/).filter(value => !/^[ \t]*$/.test(value));
    return exactCompositionRawRows(source, chapters, rawRows) ? rawRows : null;
  } catch { return null; }
}

export function compositionAdditionFits(version: CompositionVersion, rawRows: readonly string[] | null,
  previous: readonly StoredCompositionSelection[], row: StoredCompositionSelection): boolean {
  const group = previous.filter(old => old.index === row.index);
  if (version === 'v1') return !group.length &&
    (row.kind !== 'system-panel' || !!(rawRows && locateCompositionRawSpan(rawRows, row)));
  if (!rawRows || group.length > 1 ||
      (group.length === 1 && (group[0].chapter !== row.chapter || !compositionPairAllowed(group[0].kind, row.kind)))) return false;
  const span = locateCompositionRawSpan(rawRows, row);
  if (!span) return false;
  return previous.every(old => {
    const earlier = locateCompositionRawSpan(rawRows, old);
    return earlier && (span.start >= earlier.end || earlier.start >= span.end);
  });
}

export function buildCompositionManifest(source: BookAst, chapters: readonly string[][], selections: readonly StoredCompositionSelection[],
  version: CompositionVersion = 'v1', rawRows: readonly string[] | null = null) {
  if (selections.length < 2 || selections.length > MAX_COMPOSITION_PLACEMENTS ||
      new Set(selections.map(row => row.kind)).size < 2 ||
      new Set(selections.map(row => row.name.toLowerCase())).size !== selections.length ||
      selections.reduce((sum, row) => sum + row.bytes, 0) > MAX_CHILD_TOTAL ||
      ((version === 'v2' || selections.some(row => row.kind === 'system-panel')) &&
        (!rawRows || !exactCompositionRawRows(source, chapters, rawRows))) ||
      selections.some((row, index) => !validCompositionChildName(row.name) || source.chapters[row.index] !== row.chapter ||
        !childMatchesChapter(chapters, row, row.index, row.chapter) || !compositionAdditionFits(version, rawRows, selections.slice(0, index), row))) return null;
  const sorted = [...selections].sort((a, b) => {
    const chapter = a.index - b.index;
    if (chapter || version !== 'v2' || !rawRows) return chapter;
    return locateCompositionRawSpan(rawRows, a)!.start - locateCompositionRawSpan(rawRows, b)!.start;
  });
  return { schema: 'autobookforge.authored-composition.' + version,
    placements: sorted.map(row => ({ kind: row.kind, chapter_title: row.chapter.title, selection: row.name })) };
}

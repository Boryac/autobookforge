import type { BookAst } from '../types';

export interface AtxNoteLocation {
  block_index: number;
  note_id: number;
  normalized_block_utf8?: { start: number; end: number };
}

export interface AtxDuplicateDefinitionLocation {
  first_block_index: number;
  block_index: number;
  note_id: number;
  normalized_block_utf8: { start: number; end: number };
}

export interface AtxNoteReview {
  chapter_count: number;
  relink_generation?: number;
  chapters: {
    source_chapter_index: number;
    markers: (string | null)[];
    relink_target_ids?: number[];
    diagnostics: {
      unresolved_reference_count: number;
      unresolved_locations: AtxNoteLocation[];
      coverage_limited: boolean;
      locations_truncated: boolean;
      ids_truncated: boolean;
      duplicate_explicit_definition_count?: number;
      duplicate_explicit_definition_locations?: AtxDuplicateDefinitionLocation[];
      duplicate_definition_locations_truncated?: boolean;
    };
  }[];
}

export interface AtxOrdinalReview {
  total: number;
  findings: {
    source_chapter_index: number;
    kind: 'gap' | 'duplicate' | 'backstep';
    previous: number;
    current: number;
    source_utf8: { start: number; end: number };
  }[];
}

export interface AtxNoteIntake {
  manuscript: BookAst;
  note_review?: AtxNoteReview;
  ordinal_review?: AtxOrdinalReview;
}

export interface NoteLocator {
  sourceChapterIndex: number;
  blockIndex: number;
  noteId: number;
  byteStart: number;
  byteEnd: number;
  literal: string;
  relinkGeneration?: number;
  targetIds?: number[];
}

const MAX_LOCATORS = 24;
const integer = (n: number) => Number.isSafeInteger(n) && n >= 0;

// This is a receipt from the same native capture as the staged AST, not an
// independent reparse of chapter titles or a map into editable draft text.
export function previewImportOrdinalReview(book: BookAst, report: AtxOrdinalReview | undefined) {
  const limit = 64;
  const sourceLimit = 8 * 1024 * 1024;
  const validNumber = (n: number) => integer(n) && n > 0 && n <= 99_999_999;
  if (book.source_kind !== 'markdown' || book.source_encoding !== 'UTF-8'
      || !report || !integer(report.total) || report.total >= book.chapters.length
      || !Array.isArray(report.findings) || report.findings.length !== Math.min(limit, report.total)) return null;
  let chapterIndex = 0;
  let previousEnd = 0;
  for (const item of report.findings) {
    const index = item?.source_chapter_index;
    if (!integer(index) || index <= chapterIndex || index >= book.chapters.length) return null;
    const chapter = book.chapters[index];
    const heading = chapter?.blocks?.[0];
    const span = item.source_utf8;
    if (heading?.kind !== 'heading' || heading.level !== 1 || heading.text !== chapter.title
        || !span || !integer(span.start) || !integer(span.end) || span.start < previousEnd
        || span.end <= span.start || span.end > sourceLimit
        || !validNumber(item.previous) || !validNumber(item.current)) return null;
    const relation = item.current - item.previous;
    const expected = relation === 0 ? 'duplicate' : relation < 0 ? 'backstep' : relation > 1 ? 'gap' : null;
    if (expected === null || item.kind !== expected) return null;
    chapterIndex = index;
    previousEnd = span.end;
  }
  return report;
}

interface DuplicateDefinition {
  sourceChapterIndex: number;
  firstBlockIndex: number;
  repeatBlockIndex: number;
  noteId: number;
  marker: string;
}
type DuplicateEvidence =
  | { state: 'legacy' | 'held' }
  | { state: 'ready'; count: number; rows: DuplicateDefinition[]; partial: boolean };

function explicitDefinition(text: string) {
  const marker = /^\[\^([0-9]+)\]/.exec(text);
  if (!marker) return null;
  const id = Number(marker[1]);
  // Match the exact ASCII prefix emitted by the native u32 parser, with a
  // real body even when the optional colon is absent.
  const body = text.slice(marker[0].length).replace(/^\p{White_Space}+/u, '').replace(/^[:：]/u, '')
    .replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '');
  if (!integer(id) || id > 0xffffffff || !body) return null;
  return { marker: marker[0], id };
}

function duplicateEvidence(book: BookAst, report: AtxNoteReview): DuplicateEvidence {
  const rows: DuplicateDefinition[] = [];
  let count = 0;
  let supplied = 0;
  let partial = report.chapters.length < report.chapter_count;
  for (const [index, row] of report.chapters.entries()) {
    const d = row.diagnostics;
    const total = d.duplicate_explicit_definition_count;
    const locations = d.duplicate_explicit_definition_locations;
    const truncated = d.duplicate_definition_locations_truncated;
    if (total === undefined && locations === undefined && truncated === undefined) continue;
    if (total === undefined || !integer(total) || !Array.isArray(locations) || typeof truncated !== 'boolean'
      || locations.length !== Math.min(total, 64) || truncated !== (total > 64)
      || d.coverage_limited && total !== 0) return { state: 'held' };
    supplied++;
    count += total;
    if (!integer(count)) return { state: 'held' };
    partial ||= d.coverage_limited || truncated;
    if (d.coverage_limited) continue;
    const blocks = book.chapters[index].blocks;
    if (blocks.length > 4096 || blocks.reduce((n, block) => n + block.text.length, 0) > 2 * 1024 * 1024) return { state: 'held' };
    const firsts = new Map<number, number>();
    let actualCount = 0;
    const repeats: { first: number; repeat: number; noteId: number; marker: string }[] = [];
    for (const [blockIndex, { text }] of blocks.entries()) {
      const found = explicitDefinition(text);
      if (!found) continue;
      const first = firsts.get(found.id);
      if (first === undefined) firsts.set(found.id, blockIndex);
      else {
        actualCount++;
        if (repeats.length < 64) repeats.push({ first, repeat: blockIndex, noteId: found.id, marker: found.marker });
      }
    }
    // Verify each furnished pair against this exact extracted draft and validate
    // the native repeat token's UTF-8 span (the leading ASCII token has byte==unit length).
    for (const [i, item] of locations.entries()) {
      const expected = repeats[i];
      const span = item?.normalized_block_utf8;
      if (!expected || !span || item.note_id !== expected.noteId
        || item.first_block_index !== expected.first || item.block_index !== expected.repeat
        || span.start !== 0 || span.end !== expected.marker.length || span.end > 32) return { state: 'held' };
      if (rows.length < MAX_LOCATORS) rows.push({ sourceChapterIndex: index, firstBlockIndex: expected.first,
        repeatBlockIndex: expected.repeat, noteId: expected.noteId, marker: expected.marker });
    }
    if (actualCount !== total || repeats.length !== locations.length) return { state: 'held' };
  }
  return supplied ? { state: 'ready', count, rows, partial: partial || supplied !== report.chapters.length } : { state: 'legacy' };
}

export function previewImportNoteReview(book: BookAst, report: AtxNoteReview | null) {
  if (!report || report.chapter_count !== book.chapters.length || !Array.isArray(report.chapters)
      || report.chapters.length > Math.min(report.chapter_count, 32)) return null;
  let unresolved = 0;
  let partial = report.chapters.length < report.chapter_count;
  const locators: NoteLocator[] = [];
  for (const [index, row] of report.chapters.entries()) {
    if (row?.source_chapter_index !== index) return null;
    const d = row.diagnostics;
    if (!d || !integer(d.unresolved_reference_count) || !Array.isArray(d.unresolved_locations)
        || !Array.isArray(row.markers) || row.markers.length !== d.unresolved_locations.length
        || d.unresolved_locations.length > Math.min(d.unresolved_reference_count, 64)
        || typeof d.coverage_limited !== 'boolean' || typeof d.locations_truncated !== 'boolean'
        || typeof d.ids_truncated !== 'boolean') return null;
    unresolved += d.unresolved_reference_count;
    if (!integer(unresolved)) return null;
    partial ||= d.coverage_limited || d.locations_truncated || d.ids_truncated;
    const targets = row.relink_target_ids;
    const relinkable = !d.coverage_limited && !d.locations_truncated && integer(report.relink_generation ?? -1)
      && report.relink_generation! > 0 && report.relink_generation! <= 0xffffffff
      && Array.isArray(targets) && targets.length <= 128 && new Set(targets).size === targets.length
      && targets.every(id => integer(id) && id > 0 && id <= 0xffffffff);
    for (const [markerIndex, item] of d.unresolved_locations.entries()) {
      if (locators.length >= MAX_LOCATORS) break;
      const span = item?.normalized_block_utf8;
      const block = integer(item?.block_index) ? book.chapters[index].blocks[item.block_index] : undefined;
      if (!span || !block || !integer(item.note_id) || item.note_id > 0xffffffff
          || !integer(span.start) || !integer(span.end) || span.end <= span.start
          || span.end - span.start > 32 || block.text.length > 32 * 1024) continue;
      const bytes = new TextEncoder().encode(block.text);
      if (span.end > bytes.length) continue;
      try {
        // Verify UTF-8 boundaries in the same normalized text. We do not
        // recognize note syntax or choose a destination in the WebView.
        const literal = new TextDecoder('utf-8', { fatal: true }).decode(bytes.subarray(span.start, span.end));
        if (literal !== row.markers[markerIndex]) continue;
        locators.push({ sourceChapterIndex: index, blockIndex: item.block_index, noteId: item.note_id,
          byteStart: span.start, byteEnd: span.end, literal,
          ...(relinkable && block.kind === 'paragraph' && !block.translation
            ? { relinkGeneration: report.relink_generation, targetIds: targets } : {}),
        });
      } catch { /* no exact location on malformed or shifted offsets */ }
    }
  }
  return { unresolved, partial, checkedChapters: report.chapters.length, locators, duplicates: duplicateEvidence(book, report) };
}

export interface ImportNoteRelinkChoice {
  source_chapter_index: number;
  block_index: number;
  normalized_block_utf8: { start: number; end: number };
  expected_marker: string;
  unresolved_note_id: number;
  target_note_id: number;
}

export interface ImportNoteRelinkPreview {
  preview_id: number;
  source_chapter_index: number;
  chapter_id: string;
  block_index: number;
  normalized_block_utf8: { start: number; end: number };
  old_marker: string;
  replacement_marker: string;
  target_note_id: number;
  block_after_blake3: string;
}

export interface ImportNoteRelinkConfirmation {
  preview: ImportNoteRelinkPreview;
  after_text: string;
}

export function matchesNoteRelinkPreview(
  preview: ImportNoteRelinkPreview | undefined, choice: ImportNoteRelinkChoice, chapterId: string,
): preview is ImportNoteRelinkPreview {
  return !!preview && integer(preview.preview_id) && preview.preview_id > 0 && preview.preview_id <= 0xffffffff
    && preview.source_chapter_index === choice.source_chapter_index && preview.chapter_id === chapterId
    && preview.block_index === choice.block_index
    && preview.normalized_block_utf8?.start === choice.normalized_block_utf8.start
    && preview.normalized_block_utf8?.end === choice.normalized_block_utf8.end
    && preview.old_marker === choice.expected_marker && preview.target_note_id === choice.target_note_id
    && preview.replacement_marker === ('[^' + choice.target_note_id + ']')
    && typeof preview.block_after_blake3 === 'string' && /^[a-f0-9]{64}$/.test(preview.block_after_blake3);
}

/** Compare the one-use native result to the staged receipt and exact extracted source. */
export function verifiedRelinkText(
  sourceText: string, result: ImportNoteRelinkConfirmation | undefined,
  preview: ImportNoteRelinkPreview, choice: ImportNoteRelinkChoice,
): string | null {
  if (!result || !matchesNoteRelinkPreview(result.preview, choice, preview.chapter_id)
      || result.preview.preview_id !== preview.preview_id
      || result.preview.block_after_blake3 !== preview.block_after_blake3
      || sourceText.length > 16 * 1024 || typeof result.after_text !== 'string') return null;
  const bytes = new TextEncoder().encode(sourceText);
  const { start, end } = choice.normalized_block_utf8;
  if (start < 0 || end <= start || end > bytes.length || end - start > 32) return null;
  const utf8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
  try {
    if (utf8.decode(bytes.subarray(start, end)) !== preview.old_marker) return null;
    const exact = utf8.decode(bytes.subarray(0, start)) + preview.replacement_marker + utf8.decode(bytes.subarray(end));
    return result.after_text === exact ? result.after_text : null;
  } catch { return null; }
}

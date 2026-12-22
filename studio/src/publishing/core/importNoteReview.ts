import type { BookAst } from '../types';

export interface AtxNoteLocation {
  block_index: number;
  note_id: number;
  normalized_block_utf8?: { start: number; end: number };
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
    };
  }[];
}

export interface AtxNoteIntake {
  manuscript: BookAst;
  note_review?: AtxNoteReview;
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
  return { unresolved, partial, checkedChapters: report.chapters.length, locators };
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

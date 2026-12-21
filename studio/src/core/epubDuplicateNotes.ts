import type { BookAst } from '../types';

export type EpubDuplicateNoteLocation = { chapter_index: number; block_index: number; references: number };
export type EpubDuplicateNoteReview = {
  literal_fallbacks: number; locations: EpubDuplicateNoteLocation[];
  locations_truncated: boolean; unassessed_note_members: number;
};
export type EpubDuplicateNoteIntake = { manuscript: BookAst; epub_note_review: unknown };

const natural = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;

/** Treat the renderer status/positions as unavailable on any malformed native reply. */
export function checkedEpubNoteReview(book: BookAst, raw: unknown): EpubDuplicateNoteReview | null {
  if (book.source_kind !== 'epub' || !raw || typeof raw !== 'object') return null;
  const report = raw as Record<string, unknown>;
  const { literal_fallbacks, locations_truncated, unassessed_note_members } = report;
  if (!natural(literal_fallbacks) || !natural(unassessed_note_members) || typeof locations_truncated !== 'boolean'
      || !Array.isArray(report.locations) || report.locations.length > 24 || (locations_truncated && report.locations.length !== 24)) return null;
  const locations: EpubDuplicateNoteLocation[] = [];
  let total = 0;
  let lastChapter = -1;
  let lastBlock = -1;
  for (const row of report.locations) {
    if (!row || typeof row !== 'object') return null;
    const { chapter_index, block_index, references } = row as Record<string, unknown>;
    if (!natural(chapter_index) || !natural(block_index) || !natural(references) || references === 0
      || !book.chapters[chapter_index]?.blocks?.[block_index] || chapter_index < lastChapter
      || (chapter_index === lastChapter && block_index <= lastBlock)) return null;
    total += references;
    if (total > literal_fallbacks) return null;
    locations.push({ chapter_index, block_index, references });
    lastChapter = chapter_index;
    lastBlock = block_index;
  }
  if (locations_truncated ? total >= literal_fallbacks : total !== literal_fallbacks) return null;
  return { literal_fallbacks, locations, locations_truncated, unassessed_note_members };
}

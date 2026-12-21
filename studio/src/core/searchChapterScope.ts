import type { BookAst } from '../types';

export const MAX_SELECTED_SEARCH_CHAPTERS = 100;

function validId(id: string): boolean {
  return !/^\p{White_Space}*$/u.test(id) && id.length <= 256 && !/[\u0000-\u001f\u007f-\u009f]/.test(id) &&
    new TextEncoder().encode(id).length <= 256;
}

function chapterPositions(book: BookAst) {
  const positions = new Map<string, number | null>();
  book.chapters.forEach(({ id }, index) => positions.set(id, positions.has(id) ? null : index));
  return positions;
}

export function selectableSearchChapters(book: BookAst) {
  const positions = chapterPositions(book);
  return book.chapters.flatMap(({ id, title }, index) =>
    positions.get(id) === index && validId(id) ? [{ id, title, ordinal: index + 1 }] : []);
}

export function validateChapterSet(book: BookAst, ids: readonly string[]): Set<number> | null {
  if (!Array.isArray(ids) || !ids.length || ids.length > MAX_SELECTED_SEARCH_CHAPTERS) return null;
  const positions = chapterPositions(book);
  const selected = new Set<number>();
  let previous = -1;
  for (const id of ids) {
    if (typeof id !== 'string' || !validId(id)) return null;
    const position = positions.get(id);
    if (position == null || position <= previous) return null;
    selected.add(position);
    previous = position;
  }
  return selected;
}

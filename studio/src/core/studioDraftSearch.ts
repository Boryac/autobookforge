import type { BookAst } from '../types';

export const MAX_DRAFT_QUERY = 80;
export const MAX_DRAFT_HITS = 24;
export const MAX_DRAFT_SCOPE = 16;
export const MAX_DRAFT_SCOPE_OPTIONS = 1000;
const MAX_SCAN_BLOCKS = 10_000;
const MAX_SCAN_UNITS = 1_000_000;
const MAX_SCAN_CHAPTERS = 10_000;
const CONTEXT = 22;
const MAX_TITLE_UNITS = 80;

export type DraftSearchHit = { chapterId: string; blockIndex: number; chapterTitle: string; snippet: string; offset: number; literal: string };
export type DraftSearchResults = { hits: DraftSearchHit[]; limited: boolean; invalidScope?: true };

export type DraftSearchTarget = Pick<DraftSearchHit, 'chapterId' | 'blockIndex'> & {
  source: BookAst;
  current: () => boolean;
  returnToResult: () => boolean;
};

function isLowSurrogate(text: string, index: number): boolean {
  const code = text.charCodeAt(index);
  return code >= 0xdc00 && code <= 0xdfff;
}

function snippet(text: string, start: number, end: number, clipped: boolean): string {
  let from = Math.max(0, start - CONTEXT);
  let to = Math.min(text.length, end + CONTEXT);
  if (from > 0 && isLowSurrogate(text, from)) from--;
  if (to < text.length && isLowSurrogate(text, to)) to++;
  return (from ? '…' : '') + text.slice(from, to) + (to < text.length || clipped ? '…' : '');
}

export function searchStudioDraft(source: BookAst, input: string, selectedChapters?: readonly string[]): DraftSearchResults {
  const query = input.trim();
  const hits: DraftSearchHit[] = [];
  if (selectedChapters && (selectedChapters.length < 1 || selectedChapters.length > MAX_DRAFT_SCOPE ||
      source.chapters.length > MAX_DRAFT_SCOPE_OPTIONS)) return { hits, limited: false, invalidScope: true };
  if (!query || input.length > MAX_DRAFT_QUERY) return { hits, limited: false };
  if (source.chapters.length > MAX_SCAN_CHAPTERS) return { hits, limited: true };
  const counts = new Map<string, number>();
  for (const chapter of source.chapters) counts.set(chapter.id, (counts.get(chapter.id) ?? 0) + 1);
  const selected = selectedChapters ? new Set(selectedChapters) : null;
  if (selected && (selected.size !== selectedChapters!.length ||
      [...selected].some(id => !id.trim() || counts.get(id) !== 1)))
    return { hits, limited: false, invalidScope: true };
  let blocks = 0, units = MAX_SCAN_UNITS;
  for (const chapter of source.chapters) {
    if (!chapter.id.trim() || counts.get(chapter.id) !== 1 || (selected && !selected.has(chapter.id))) continue;
    for (const [blockIndex, block] of chapter.blocks.entries()) {
      if (++blocks > MAX_SCAN_BLOCKS || units === 0) return { hits, limited: true };
      if (block.kind === 'separator') continue;
      const clipped = block.text.length > units;
      let end = Math.min(block.text.length, units);
      if (clipped && isLowSurrogate(block.text, end)) end--;
      const bounded = clipped ? block.text.slice(0, end) : block.text;
      units -= end;
      const offset = bounded.indexOf(query);
      if (offset !== -1) {
        if (hits.length === MAX_DRAFT_HITS) return { hits, limited: true };
        const titleEnd = MAX_TITLE_UNITS - Number(isLowSurrogate(chapter.title, MAX_TITLE_UNITS));
        const chapterTitle = chapter.title.length > MAX_TITLE_UNITS ? chapter.title.slice(0, titleEnd) + '…' : chapter.title;
        hits.push({ chapterId: chapter.id, blockIndex, chapterTitle, offset, literal: query,
          snippet: snippet(bounded, offset, offset + query.length, clipped) });
      }
      if (clipped) return { hits, limited: true };
    }
  }
  return { hits, limited: false };
}

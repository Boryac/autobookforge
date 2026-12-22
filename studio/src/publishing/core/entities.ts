import type { BookAst } from '../types';

export interface EntityEntry {
  id: string;
  kind: 'character' | 'term';
  label: string;
  aliases: string[];
  chapter_ids: string[];
  confirmed_by_dictionary: boolean;
}

export interface EntityMention {
  anchor: { chapter_id: string; chapter_index: number; block_index: number | null };
  start_utf16: number;
  end_utf16: number;
  surface: string;
  candidate_ids: string[];
}

export interface EntityIndex {
  entries: EntityEntry[];
  mentions: EntityMention[];
  truncated: boolean;
}

export interface EntityFocus {
  source: BookAst;
  mention: EntityMention;
  entryId: string;
  candidates: string[];
}

export function resolveMention(ast: BookAst, mention: EntityMention) {
  const { chapter_id, block_index } = mention.anchor;
  const chapterIndex = ast.chapters.findIndex(chapter => chapter.id === chapter_id);
  if (chapterIndex < 0 || ast.chapters.findIndex((chapter, index) => index !== chapterIndex && chapter.id === chapter_id) >= 0 ||
      block_index == null || !Number.isSafeInteger(block_index) || block_index < 0) return null;
  const chapter = ast.chapters[chapterIndex];
  const block = chapter.blocks[block_index];
  if (!block) return null;
  const { start_utf16: start, end_utf16: end } = mention;
  const lowSurrogate = (position: number) => (block.text.charCodeAt(position) & 0xFC00) === 0xDC00;
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start < 0 || end <= start || end > block.text.length ||
      lowSurrogate(start) || lowSurrogate(end) || block.text.slice(start, end) !== mention.surface) return null;
  return { chapterIndex, chapter, blockIndex: block_index, text: block.text, start, end };
}

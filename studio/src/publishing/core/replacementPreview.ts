import type { BookAst } from '../types';
import type { ProofItem } from '../state/store';

export interface ReplacementLocation { chapter: number; block: number }
const MAX_REPLACEMENT_BLOCKS = 500;
const PART_LENGTH = 2048;

/** Accept only a complete, position-matched text delta within the requested scope. */
export function reviewReplacement(source: BookAst, proposed: BookAst, expected: number,
  allowsChapter: (chapter: number, id: string) => boolean = () => true) {
  if (!Number.isSafeInteger(expected) || expected < 1 || expected > MAX_REPLACEMENT_BLOCKS
    || source.chapters.length !== proposed.chapters.length) return null;
  const locations: ReplacementLocation[] = [];
  const chapters = source.chapters.slice();
  for (const [chapter, current] of source.chapters.entries()) {
    const next = proposed.chapters[chapter];
    if (current.id !== next?.id || current.title !== next.title || current.blocks.length !== next.blocks.length) return null;
    let blocks: typeof current.blocks | undefined;
    for (const [block, before] of current.blocks.entries()) {
      const after = next.blocks[block];
      if (!after || before.kind !== after.kind || before.level !== after.level || before.translation !== after.translation
        || typeof after.text !== 'string') return null;
      if (before.text === after.text) continue;
      if (locations.length === expected || !allowsChapter(chapter, current.id)) return null;
      locations.push({ chapter, block });
      blocks ??= current.blocks.slice();
      blocks[block] = { ...before, text: after.text };
    }
    if (blocks) chapters[chapter] = { ...current, blocks };
  }
  return locations.length === expected ? { locations, revised: { ...source, chapters } } : null;
}

function sectionBoundary(text: string, index: number): number {
  const at = Math.min(index * PART_LENGTH, text.length);
  if (at === 0 || at === text.length) return at;
  const before = text.charCodeAt(at - 1), after = text.charCodeAt(at);
  return (before >= 0xd800 && before <= 0xdbff && after >= 0xdc00 && after <= 0xdfff)
    || (before === 13 && after === 10) ? at - 1 : at;
}

export function replacementTextSection(text: string, index: number) {
  const total = Math.max(1, Math.ceil(text.length / PART_LENGTH));
  const page = Math.min(Math.max(0, index), total - 1);
  return { total, text: text.slice(sectionBoundary(text, page), sectionBoundary(text, page + 1)) };
}

/** Temporary in-memory index; existing proposal IDs and source titles remain separate from the text index. */
export function buildOverlayIndex(source: BookAst, suggestions: readonly ProofItem[]) {
  const records: ProofItem[][] = source.chapters.map(() => []);
  for (const item of suggestions) {
    const { chapter_index, block_index } = item.patch;
    if (item.status === 'Proposed' && source.chapters[chapter_index]?.blocks[block_index]?.text === item.src) {
      records[chapter_index].push(item);
    }
  }
  return {
    book: { ...source, chapters: source.chapters.map((chapter, index) => ({
      ...chapter,
      blocks: records[index].map(item => ({ kind: 'paragraph' as const, text: [item.from, item.to, item.note].filter(Boolean).join('\n') })),
    })) },
    records,
  };
}

/** One in-memory step; never rolls another import or later content edit back. */
export interface ReplacementUndo {
  imported: BookAst;
  before: BookAst['chapters'];
  after: BookAst['chapters'];
}

export function undoReplacement(current: BookAst | null, imported: BookAst | null, undo: ReplacementUndo | null): BookAst | null {
  if (!current || !undo || imported !== undo.imported || current.chapters !== undo.after) return null;
  return { ...current, chapters: undo.before };
}

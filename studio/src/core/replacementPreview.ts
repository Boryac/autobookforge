import type { BookAst } from '../types';
import type { ProofItem } from '../state/store';

export interface DraftSample { chapter: number; block: number; before: string; after: string }

export function replacementSamples(source: BookAst, proposed: BookAst, limit = 8): DraftSample[] {
  const rows: DraftSample[] = [];
  for (const [chapter, currentChapter] of source.chapters.entries()) {
    for (const [block, current] of currentChapter.blocks.entries()) {
      const next = proposed.chapters[chapter]?.blocks[block]?.text;
      if (next === undefined || next === current.text) continue;
      const before = Array.from(current.text);
      const after = Array.from(next);
      let left = 0;
      while (left < before.length && left < after.length && before[left] === after[left]) left++;
      const start = Math.max(0, left - 24);
      const sample = (chars: string[]) => (start ? '…' : '') + chars.slice(start, start + 120).join('') + (chars.length > start + 120 ? '…' : '');
      rows.push({ chapter, block, before: sample(before), after: sample(after) });
      if (rows.length >= limit) return rows;
    }
  }
  return rows;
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

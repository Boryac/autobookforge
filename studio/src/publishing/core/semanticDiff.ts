import type { BlockDto, BookAst } from '../types';

type ChangeKind = 'added' | 'removed' | 'modified';
export interface MetadataChange { field: string; before: string | null; after: string | null }
export interface ChapterLocation { index: number; title: string }
export interface BlockLocation { index: number; excerpt: string }
export interface BlockChange {
  kind: ChangeKind;
  before: BlockLocation | null;
  after: BlockLocation | null;
  reordered: boolean;
  changed_fields: string[];
}
export interface BlockAmbiguity {
  excerpt: string;
  before_indices: number[];
  after_indices: number[];
  reason: string;
}
export interface ChapterChange {
  id: string;
  kind: ChangeKind;
  before: ChapterLocation | null;
  after: ChapterLocation | null;
  renamed: boolean;
  reordered: boolean;
  blocks: BlockChange[];
  ambiguous_blocks: BlockAmbiguity[];
}
export interface SemanticDiffReport {
  metadata: MetadataChange[];
  chapters: ChapterChange[];
  ambiguous_chapters: { chapter_id: string; before_indices: number[]; after_indices: number[]; reason: string }[];
}

export type SemanticDiffFilter = 'all' | 'text' | 'structure' | 'unmatched';

export function filterSemanticDiff(report: SemanticDiffReport, filter: SemanticDiffFilter): SemanticDiffReport {
  if (filter === 'all') return report;
  const chapters = report.chapters.flatMap(chapter => {
    const blocks = chapter.blocks.filter(block => filter === 'text'
      ? block.changed_fields.includes('text') ||
        (block.kind !== 'modified' && Boolean(block.before?.excerpt || block.after?.excerpt))
      : filter === 'structure' && (block.kind !== 'modified' || block.reordered ||
        block.changed_fields.some(field => field !== 'text')));
    const ambiguous_blocks = filter === 'unmatched' ? chapter.ambiguous_blocks : [];
    const chapterLevel = filter === 'structure' && (chapter.kind !== 'modified' || chapter.renamed || chapter.reordered);
    return chapterLevel || blocks.length || ambiguous_blocks.length ? [{ ...chapter, blocks, ambiguous_blocks }] : [];
  });
  return {
    metadata: filter === 'structure' ? report.metadata : [],
    chapters,
    ambiguous_chapters: filter === 'unmatched' ? report.ambiguous_chapters : [],
  };
}


function trimWhitespace(text: string): string {
  return text.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '');
}

function normalizedBlockText(text: string, kind: BlockDto['kind']): string {
  const squeeze = (value: string) => trimWhitespace(value).replace(/\p{White_Space}+/gu, ' ');
  return kind === 'verse' || kind === 'dialogue' ? trimWhitespace(text).split(/\r?\n/u).map(squeeze).join('\n') : squeeze(text);
}

export function clipSemanticEvidence(text: string, limit = 240): string {
  let result = '';
  let count = 0;
  for (const char of text) {
    if (count++ === limit) return result + '\u2026';
    result += char;
  }
  return result;
}

function blockAt(
  book: BookAst, id: string, chapter: ChapterLocation | null, block: BlockLocation | null,
): BlockDto | undefined {
  if (!id || !chapter || !block || !Number.isSafeInteger(chapter.index) || !Number.isSafeInteger(block.index) ||
      chapter.index < 0 || block.index < 0) return undefined;
  const match = book.chapters[chapter.index];
  if (match?.id !== id || match.title !== chapter.title ||
      book.chapters.some((item, index) => index !== chapter.index && item.id === id)) return undefined;
  const candidate = match.blocks[block.index];
  // Match the existing native preview signature as a second anchor check.
  return candidate && clipSemanticEvidence(normalizedBlockText(candidate.text, candidate.kind), 120) === block.excerpt
    ? candidate : undefined;
}

/**
 * Each supplied anchor must resolve to the unique reported chapter and block.
 * A missing side is allowed only for an actual added or removed block.
 */
export function semanticTextEvidence(
  before: BookAst, after: BookAst, chapter: ChapterChange, block: BlockChange,
): { before: string | null; after: string | null } | null {
  const old = block.before;
  const next = block.after;
  if (block.kind === 'modified' && (!old || !next || !block.changed_fields.includes('text'))
    || block.kind === 'added' && (old || !next)
    || block.kind === 'removed' && (!old || next)
    || chapter.ambiguous_blocks.some(item => Boolean(
      old && item.before_indices.includes(old.index) || next && item.after_indices.includes(next.index)))) return null;
  const left = old ? blockAt(before, chapter.id, chapter.before, old) : undefined;
  const right = next ? blockAt(after, chapter.id, chapter.after, next) : undefined;
  if (old && !left || next && !right || !left && !right) return null;
  if (left && right && normalizedBlockText(left.text, left.kind) === normalizedBlockText(right.text, right.kind)) return null;
  return { before: left?.text ?? null, after: right?.text ?? null };
}

/** Display the author's translation values from the exact pair, never from a guessed similar passage. */
export function translationEvidence(
  before: BookAst, after: BookAst, chapter: ChapterChange, block: BlockChange,
): { before: string | null; after: string | null } | null {
  const { before: oldBlock, after: newBlock } = block;
  if (block.kind !== 'modified' || !block.changed_fields.includes('translation') ||
      !oldBlock || !newBlock || chapter.ambiguous_blocks.some(item =>
        item.before_indices.includes(oldBlock.index) || item.after_indices.includes(newBlock.index))) return null;
  const left = blockAt(before, chapter.id, chapter.before, oldBlock);
  const right = blockAt(after, chapter.id, chapter.after, newBlock);
  if (!left || !right) return null;
  const leftText = left.translation ?? null;
  const rightText = right.translation ?? null;
  if (normalizedBlockText(leftText ?? '', left.kind) === normalizedBlockText(rightText ?? '', right.kind)) return null;
  return { before: leftText, after: rightText };
}


export function ambiguousOccurrences(
  book: BookAst, chapterId: string, chapter: ChapterLocation | null, excerpt: string, indices: readonly number[],
) {
  const distinct = new Set(indices);
  const count = Math.min(indices.length, 8);
  const rows = indices.slice(0, count).flatMap<{ index: number; context: { previous: string | null; occurrence: string; next: string | null } | null }>((index, i, shown) => {
    if (shown.indexOf(index) !== i) return [];
    const hit = blockAt(book, chapterId, chapter, { index, excerpt });
    if (!hit || !chapter) return [{ index, context: null }];
    const blocks = book.chapters[chapter.index].blocks;
    return [{ index, context: {
      previous: blocks[index - 1] ? clipSemanticEvidence(blocks[index - 1].text, 120) : null,
      occurrence: clipSemanticEvidence(hit.text, 120),
      next: blocks[index + 1] ? clipSemanticEvidence(blocks[index + 1].text, 120) : null,
    } }];
  });
  return { rows, partial: indices.length > count || distinct.size !== indices.length };
}

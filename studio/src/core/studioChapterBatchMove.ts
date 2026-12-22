import type { BookAst } from '../types';

export const maxBatchMoveChapters = 200;
export type ChapterBatchMoveRequest = { selected: readonly string[]; after: string };

export function prepareStudioChapterBatchMove(source: BookAst, { selected, after }: ChapterBatchMoveRequest): BookAst | null {
  if (source.chapters.length > maxBatchMoveChapters || selected.length < 2 || selected.length > 4) return null;
  const ids = new Set(source.chapters.map(chapter => chapter.id));
  const targets = new Set(selected);
  if (ids.size !== source.chapters.length || source.chapters.some(chapter => !chapter.id.trim()) ||
      targets.size !== selected.length || !ids.has(after) || targets.has(after) || selected.some(id => !ids.has(id))) return null;
  const picked = source.chapters.filter(chapter => targets.has(chapter.id));
  const chapters = source.chapters.filter(chapter => !targets.has(chapter.id));
  const anchorIndex = chapters.findIndex(chapter => chapter.id === after);
  chapters.splice(anchorIndex + 1, 0, ...picked);
  return chapters.every((chapter, index) => source.chapters[index] === chapter) ? null : { ...source, chapters };
}

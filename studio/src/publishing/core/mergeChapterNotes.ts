import type { ChapterDto } from '../types';
import { chapterNotes } from './chapterNotes';

export function mergeChapterNotes(first: ChapterDto, second: ChapterDto) {
  const a = chapterNotes(first, true);
  const b = chapterNotes(second, true);
  if (a.status === 'limit' || b.status === 'limit') return { result: 'limit' as const };
  const left = new Set(a.definitionNumbers);
  const right = new Set(b.definitionNumbers);
  const collisions = [...left].filter(key => right.has(key));
  const leftToRight = [...new Set(a.refs.map(ref => ref.number))].filter(key => !left.has(key) && right.has(key));
  const rightToLeft = [...new Set(b.refs.map(ref => ref.number))].filter(key => !right.has(key) && left.has(key));
  if (collisions.length || leftToRight.length || rightToLeft.length) {
    return { result: 'blocked' as const, collisions, leftToRight, rightToLeft };
  }
  return { result: 'clear' as const };
}

import type { ChapterDto } from '../types';
import { chapterNotes } from './chapterNotes';

export function splitChapterPreview(chapter: ChapterDto, value: string) {
  if (!/^\d{1,8}$/.test(value)) return null;
  const at = Number(value);
  if (at < 1 || at >= chapter.blocks.length) return null;
  const notes = chapterNotes(chapter, true);
  const crossing = notes.status === 'ready' ? [...new Set(notes.refs
    .filter(ref => ref.definitionBlock !== undefined && (ref.blockIndex < at) !== (ref.definitionBlock < at))
    .map(ref => ref.number))] : [];
  const unresolved = notes.status === 'ready' ? notes.refs.filter(ref => ref.state !== 'linked').length : 0;
  const describe = (block: ChapterDto['blocks'][number]) => ({
    kind: block.kind,
    excerpt: block.text.length > 100 ? block.text.slice(0, 100).replace(/[\uD800-\uDBFF]$/, '') + '...' : block.text,
  });
  return { at, before: describe(chapter.blocks[at - 1]), after: describe(chapter.blocks[at]),
    left: at, right: chapter.blocks.length - at, crossing, unresolved, noteCheckLimited: notes.status === 'limit' };
}

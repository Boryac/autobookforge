import type { BookAst, ChapterDto } from '../types';

export type MoveDirection = 'up' | 'down' | 'first' | 'last';

export function moveSelection(ids: readonly string[], selected: ReadonlySet<string>, direction: MoveDirection): string[] {
  if (direction === 'first' || direction === 'last') {
    const chosen = ids.filter(id => selected.has(id));
    const other = ids.filter(id => !selected.has(id));
    return direction === 'first' ? [...chosen, ...other] : [...other, ...chosen];
  }
  const next = [...ids];
  const step = direction === 'up' ? 1 : -1;
  for (let index = step === 1 ? 1 : next.length - 2; index > -1 && index < next.length; index += step) {
    const adjacent = index - step;
    if (selected.has(next[index]) && !selected.has(next[adjacent])) {
      [next[index], next[adjacent]] = [next[adjacent], next[index]];
    }
  }
  return next;
}

export function orderedChapters(chapters: ChapterDto[], ids: string[]): ChapterDto[] {
  const byId = new Map(chapters.map(chapter => [chapter.id, chapter]));
  if (chapters.length !== ids.length || byId.size !== chapters.length) throw new Error('Invalid chapter ordering');
  return ids.map(id => {
    const chapter = byId.get(id);
    if (!chapter) throw new Error('Invalid chapter ordering');
    byId.delete(id);
    return chapter;
  });
}

export interface OutlineMovePreview {
  ids: string[];
  moves: { id: string; title: string; before: number; after: number; selected: boolean }[];
  fragmentedVolumes: { id: string; name: string }[];
}

export function outlineMovePreview(ast: BookAst, selected: ReadonlySet<string>, direction: MoveDirection): OutlineMovePreview | null {
  const ids = ast.chapters.map(chapter => chapter.id);
  const before = new Map(ids.map((id, index) => [id, index]));
  if (before.size !== ids.length || ids.some(id => !id.trim()) ||
      !selected.size || [...selected].some(id => !before.has(id))) return null;
  return previewOrder(ast, selected, before, moveSelection(ids, selected, direction));
}

/** Preserve the historical move-to-index semantics, but identify both endpoints
 * by their exact current IDs; presentation titles are not identifiers. */
export function outlineSingleMovePreview(ast: BookAst, sourceId: string, targetId: string): OutlineMovePreview | null {
  const ids = ast.chapters.map(chapter => chapter.id);
  const before = new Map(ids.map((id, index) => [id, index]));
  if (before.size !== ids.length || ids.some(id => !id.trim()) || sourceId === targetId) return null;
  const from = before.get(sourceId);
  const to = before.get(targetId);
  if (from === undefined || to === undefined) return null;
  const next = [...ids];
  next.splice(from, 1);
  next.splice(to, 0, sourceId);
  return previewOrder(ast, new Set([sourceId]), before, next);
}

function previewOrder(ast: BookAst, selected: ReadonlySet<string>, before: Map<string, number>, next: string[]): OutlineMovePreview | null {
  const after = new Map(next.map((id, index) => [id, index]));
  const moves = ast.chapters.flatMap(({ id, title }, index) => {
    const target = after.get(id)!;
    return target !== index ? [{ id, title, before: index + 1, after: target + 1, selected: selected.has(id) }] : [];
  });
  if (!moves.length) return null;

  const fragmentedVolumes = (ast.studio_volumes ?? []).flatMap(volume => {
    const members = new Set(volume.chapter_ids);
    if (members.size < 2 || [...members].some(id => !before.has(id))) return [];
    const span = (positions: Map<string, number>) => {
      let min = next.length;
      let max = -1;
      for (const id of members) {
        const position = positions.get(id)!;
        min = Math.min(min, position);
        max = Math.max(max, position);
      }
      return max - min + 1;
    };
    return span(before) === members.size && span(after) > members.size ? [{ id: volume.id, name: volume.name }] : [];
  });
  return { ids: next, moves, fragmentedVolumes };
}

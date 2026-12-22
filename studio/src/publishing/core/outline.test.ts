import { describe, expect, it } from 'vitest';
import { moveSelection, orderedChapters } from './outline';
import type { ChapterDto } from '../types';

const ids = ['a', 'b', 'c', 'd', 'e'];
const selected = new Set(['b', 'd']);

describe('bulk chapter reorder', () => {
  it('moves selected chapters without changing their relative order', () => {
    expect(moveSelection(ids, selected, 'up')).toEqual(['b', 'a', 'd', 'c', 'e']);
    expect(moveSelection(ids, selected, 'down')).toEqual(['a', 'c', 'b', 'e', 'd']);
    expect(moveSelection(ids, selected, 'first')).toEqual(['b', 'd', 'a', 'c', 'e']);
    expect(moveSelection(ids, selected, 'last')).toEqual(['a', 'c', 'e', 'b', 'd']);
    expect(ids).toEqual(['a', 'b', 'c', 'd', 'e']);
  });
  it('validates every stable ID exactly once and retains original chapter objects', () => {
    const chapters: ChapterDto[] = ids.map(id => ({ id, title: id, blocks: [], word_count: 0 }));
    expect(orderedChapters(chapters, ['b', 'a', 'c', 'd', 'e'])[0]).toBe(chapters[1]);
    expect(() => orderedChapters(chapters, ['b', 'b', 'c', 'd', 'e'])).toThrow();
    expect(() => orderedChapters(chapters, ['x', 'a', 'c', 'd', 'e'])).toThrow();
    expect(() => orderedChapters(chapters, ['a'])).toThrow();
  });
});

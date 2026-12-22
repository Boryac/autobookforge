import { describe, expect, it } from 'vitest';
import { applyImportReview, importReview, moveReviewedChapter, reviewedChapterIndices, supportedImportPath } from './importReview';
import type { BookAst } from '../types';

const parsed: BookAst = {
  title: 'Original', author: 'Author', source_kind: 'epub', total_blocks: 2, word_count: 10,
  chapters: [
    { id: 'intro', title: 'Old intro', word_count: 5, blocks: [{ kind: 'paragraph', text: 'Text' }] },
    { id: 'end', title: 'Old end', word_count: 5, blocks: [{ kind: 'paragraph', text: 'Text' }] },
  ],
};

describe('import review', () => {
  it('matches the engine formats without treating unsupported formats as imported', () => {
    expect(supportedImportPath('C:/books/Old BOOK.EPUB')).toBe(true);
    expect(supportedImportPath('book.docx')).toBe(false);
  });
  it('stages fixes without touching the original or changing stable chapter IDs/content', () => {
    const draft = importReview(parsed);
    draft.title = ' Revised ';
    draft.author = ' ';
    draft.chapters.intro = ' First ';
    const next = applyImportReview(parsed, draft);
    expect(next.title).toBe('Revised');
    expect(next.author).toBeUndefined();
    expect(next.chapters[0]).toEqual({ ...parsed.chapters[0], title: 'First' });
    expect(parsed.title).toBe('Original');
    expect(parsed.chapters[0].title).toBe('Old intro');
  });
  it('only accepts an explicit permutation of stable source IDs and keeps grouped order fixed', () => {
    const draft = importReview(parsed);
    const moved = moveReviewedChapter(parsed, draft, 1, -1);
    expect(moved.chapterOrder).toEqual(['end', 'intro']);
    expect(reviewedChapterIndices(parsed, moved)).toEqual([1, 0]);
    expect(applyImportReview(parsed, moved).chapters).toEqual([parsed.chapters[1], parsed.chapters[0]]);
    expect(moveReviewedChapter(parsed, moved, 1, 1).chapterOrder).toBeUndefined();
    for (const chapterOrder of [['end'], ['intro', 'intro'], ['intro', 'unknown']]) {
      expect(() => applyImportReview(parsed, { ...draft, chapterOrder })).toThrow('IMPORT_CHAPTER_ORDER_INVALID');
    }
    const grouped = { ...parsed, studio_volumes: [{ id: 'one', name: 'Volume', chapter_ids: ['intro', 'end'] }] };
    expect(moveReviewedChapter(grouped, draft, 1, -1)).toBe(draft);
    expect(() => applyImportReview(grouped, moved)).toThrow('IMPORT_CHAPTER_ORDER_INVALID');
    expect(applyImportReview(grouped, { ...draft, title: 'Renamed' }).title).toBe('Renamed');
  });
  it('rejects an empty manuscript or blank titles', () => {
    const draft = importReview(parsed);
    expect(() => applyImportReview(parsed, { ...draft, title: ' ' })).toThrow();
    expect(() => applyImportReview(parsed, { ...draft, chapters: { ...draft.chapters, intro: ' ' } })).toThrow();
    expect(() => applyImportReview({ ...parsed, chapters: [] }, draft)).toThrow();
  });
});

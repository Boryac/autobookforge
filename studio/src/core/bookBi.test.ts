import { expect, it } from 'vitest';
import { mockInvoke } from '../mock';
import type { BookAst, BookBiReport } from '../types';

it('does not let heading or separator length affect the body readability estimate in the real browser adapter', async () => {
  const body = '\u706f\u4eae\u4e86\u3002';
  const title = '\u{1F319}\u76ee\u5f55'.repeat(90);
  const separator = '\u2014\u2014'.repeat(80);
  const chapter = (id: string) => ({
    id, title: id, word_count: 4, blocks: [{ kind: 'paragraph' as const, text: body }],
  });
  const baseline: BookAst = { title: 'Fixture', source_kind: 'txt', word_count: 8, total_blocks: 2,
    chapters: [chapter('plain'), chapter('styled')] };
  const decorated: BookAst = { ...baseline, total_blocks: 4, chapters: [baseline.chapters[0], {
    ...baseline.chapters[1], blocks: [{ kind: 'heading', level: 2, text: title }, { kind: 'separator', text: separator },
      ...baseline.chapters[1].blocks],
  }] };
  const ordinary = await mockInvoke<BookBiReport>('book_bi', { ast: baseline });
  const report = await mockInvoke<BookBiReport>('book_bi', { ast: decorated });
  expect(report.chapters.map(chapter => chapter.avg_sentence_len)).toEqual([4, 4]);
  expect(report.chapters.map(chapter => chapter.readability)).toEqual(ordinary.chapters.map(chapter => chapter.readability));
  expect(report.readability).toBe(ordinary.readability);
  expect(report.chapters[1].headings).toBe(1);
  expect(report.total_chars).toBe(ordinary.total_chars + Array.from(title + separator).length);
  const actualLongText = '\u706f'.repeat(60) + '\u3002';
  const long = await mockInvoke<BookBiReport>('book_bi', { ast: { ...baseline, chapters: [{
    ...baseline.chapters[0], blocks: [{ kind: 'paragraph', text: actualLongText }],
  }] } });
  expect(long.chapters[0].avg_sentence_len).toBe(61);
  expect(long.readability).toBeLessThan(report.readability);
});

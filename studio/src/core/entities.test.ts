import { expect, it } from 'vitest';
import { resolveMention, type EntityMention } from './entities';
import type { BookAst } from '../types';

const text = '😀 术语段';
const sample: BookAst = {
  title: 'Fixture', source_kind: 'txt', total_blocks: 1, word_count: 3,
  chapters: [{ id: 'stable', title: 'Chapter', blocks: [{ kind: 'paragraph', text }], word_count: 3 }],
};
const mention: EntityMention = {
  anchor: { chapter_id: 'stable', chapter_index: 9, block_index: 0 },
  start_utf16: 3, end_utf16: 5, surface: '术语', candidate_ids: ['one', 'two'],
};
it('uses current stable chapter identity and verifies exact UTF-16 text', () => {
  expect(resolveMention(sample, mention)).toMatchObject({ chapterIndex: 0, start: 3, end: 5, text });
  expect(resolveMention(sample, { ...mention, surface: 'other' })).toBeNull();
  expect(resolveMention(sample, { ...mention, start_utf16: 1, end_utf16: 2, surface: text.slice(1, 2) })).toBeNull();
  expect(resolveMention({ ...sample, chapters: [...sample.chapters, ...sample.chapters] }, mention)).toBeNull();
});

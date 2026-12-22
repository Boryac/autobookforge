import { describe, expect, it } from 'vitest';
import { buildOverlayIndex, replacementTextSection, reviewReplacement, undoReplacement } from './replacementPreview';
import type { BookAst } from '../types';
import type { ProofItem } from '../state/store';

const text = '甲乙😀 原句。后文。';
const source: BookAst = { title: 'Sample', source_kind: 'txt', total_blocks: 1, word_count: 9, chapters: [
  { id: 'ch1', title: '正文', word_count: 9, blocks: [{ kind: 'paragraph', text }] },
] };

describe('replacement preview and suggestion index', () => {
  it('shows only changed blocks from the actual proposed AST without modifying source', () => {
    const next: BookAst = { ...source, chapters: [{ ...source.chapters[0], blocks: [{ kind: 'paragraph', text: '甲乙😀 新。后文。' }] }] };
    expect(reviewReplacement(source, next, 1)).toEqual({ locations: [{ chapter: 0, block: 0 }], revised: next });
    expect(reviewReplacement(source, source, 1)).toBeNull();
    expect(reviewReplacement(source, next, 2)).toBeNull();
    expect(reviewReplacement(source, next, 1, () => false)).toBeNull();
    expect(source.chapters[0].blocks[0].text).toBe(text);
  });
  it('does not split either Unicode surrogate pairs or CRLF at a section boundary', () => {
    const prefix = 'x'.repeat(2047);
    for (const tail of ['😀 tail', '\r\n next']) {
      expect(replacementTextSection(prefix + tail, 0)).toEqual({ total: 2, text: prefix });
      expect(replacementTextSection(prefix + tail, 1)).toEqual({ total: 2, text: tail });
    }
  });
  it('indexes only current pending suggestions and returns the existing source coordinates', () => {
    const item = {
      id: 7, src: text, from: '原句', to: '新句', note: '术语', status: 'Proposed',
      patch: { chapter_index: 0, block_index: 0 },
    } as ProofItem;
    const { book, records } = buildOverlayIndex(source, [
      item,
      { ...item, id: 8, status: 'Approved' },
      { ...item, id: 9, src: 'old version' },
    ]);
    expect(book.chapters[0].blocks.map(block => block.text)).toEqual(['原句\n新句\n术语']);
    expect(records[0][0]?.id).toBe(7);
    expect(records[0][0]?.patch.block_index).toBe(0);
  });
});

it('undoes the exact chapter revision while preserving metadata and refuses equal-looking unrelated drafts', () => {
  const after = source.chapters.map(chapter => ({ ...chapter }));
  const committed = { ...source, title: 'Updated title', chapters: after };
  const receipt = { imported: source, before: source.chapters, after };
  expect(undoReplacement(committed, source, receipt)).toEqual({ ...committed, chapters: source.chapters });
  expect(undoReplacement({ ...committed, chapters: [...after] }, source, receipt)).toBeNull();
  expect(undoReplacement(committed, { ...source }, receipt)).toBeNull();
});

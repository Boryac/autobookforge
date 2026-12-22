import { expect, it } from 'vitest';
import type { BookAst, ChapterDto } from '../types';
import { prepareStudioChapterInsertion, prepareStudioChapterMerge, prepareStudioChapterSplit, suggestStudioChapterBalance } from './studioChapterSplit';

const chapter: ChapterDto = { id: 'original', title: 'Old chapter', word_count: 5,
  blocks: [{ kind: 'paragraph', text: '🦉' }, { kind: 'heading', level: 2, text: '中' },
    { kind: 'quote', text: 'abc' }] };
const other: ChapterDto = { id: 'chapter-split-1', title: 'Keep', word_count: 0, blocks: [] };
const fixture: BookAst = { title: 'outline', source_kind: 'epub', total_blocks: 3, word_count: 5, chapters: [chapter, other] };
const choice = { chapterId: chapter.id, firstRightIndex: 1, firstRightBlock: chapter.blocks[1], newTitle: ' New chapter ' };

it('preserves block identity, body order and exact counts while allocating a unique new chapter ID', () => {
  const plan = prepareStudioChapterSplit(fixture, choice)!;
  expect(plan.next.chapters.map(ch => ch.id)).toEqual(['original', 'chapter-split-2', 'chapter-split-1']);
  expect(plan.right.title).toBe('New chapter');
  expect(plan.left.title).toBe(chapter.title);
  expect(plan.left.word_count).toBe(1);
  expect(plan.right.word_count).toBe(4);
  const joined = [...plan.left.blocks, ...plan.right.blocks];
  expect(joined).toHaveLength(3);
  for (const [i, block] of joined.entries()) expect(block).toBe(chapter.blocks[i]);
  expect(plan.next.chapters[2]).toBe(other);
  expect(plan.next.total_blocks).toBe(fixture.total_blocks);
  expect(plan.next.word_count).toBe(5);
  expect(fixture.chapters).toHaveLength(2);
});

it('declines stale boundary, first or end position, invalid title, and duplicate identity', () => {
  expect(prepareStudioChapterSplit(fixture, { ...choice, firstRightBlock: { ...choice.firstRightBlock } })).toBeNull();
  expect(prepareStudioChapterSplit(fixture, { ...choice, firstRightIndex: 0 })).toBeNull();
  expect(prepareStudioChapterSplit(fixture, { ...choice, firstRightIndex: 3 })).toBeNull();
  expect(prepareStudioChapterSplit(fixture, { ...choice, newTitle: ' ' })).toBeNull();
  expect(prepareStudioChapterSplit({ ...fixture, chapters: [chapter, chapter] }, choice)).toBeNull();
});

it('merges only the exact adjacent chapter and preserves its authored title and both block arrays', () => {
  const right: ChapterDto = { id: 'right', title: '  原题🦉  ', word_count: 1,
    blocks: [{ kind: 'paragraph', text: '末' }] };
  const book = { ...fixture, chapters: [chapter, right, other], total_blocks: 4, word_count: 6 };
  const request = { leftId: chapter.id, rightChapter: right, keepRightTitleAsHeading: true } as const;
  const plan = prepareStudioChapterMerge(book, request)!;
  expect(plan.next.chapters.map(ch => ch.id)).toEqual([chapter.id, other.id]);
  const merged = plan.next.chapters[0];
  expect(merged.title).toBe(chapter.title);
  expect(merged.blocks[3]).toEqual({ kind: 'heading', level: 2, text: right.title });
  expect(merged.blocks[4]).toBe(right.blocks[0]);
  for (const [i, block] of chapter.blocks.entries()) expect(merged.blocks[i]).toBe(block);
  expect(plan.next.chapters[1]).toBe(other);
  expect(plan.next.total_blocks).toBe(5);
  expect(plan.next.word_count).toBe(13);
  expect(merged.word_count).toBe(13);
  expect(prepareStudioChapterMerge(book, { ...request, rightChapter: other })).toBeNull();
  expect(prepareStudioChapterMerge(book, { ...request, rightChapter: { ...right } })).toBeNull();
  expect(prepareStudioChapterMerge({ ...book, chapters: [chapter, right, right] }, request)).toBeNull();
});

it('suggests only a clear existing heading boundary in a measured long chapter', () => {
  const peer = (id: string): ChapterDto => ({ id, title: id, word_count: 600, blocks: [{ kind: 'paragraph', text: 'x'.repeat(600) }] });
  const peers = Array.from({ length: 4 }, (_, i) => peer('peer-' + i));
  const heading = { kind: 'heading' as const, level: 2, text: 'Heading' };
  const long: ChapterDto = { id: 'long', title: 'Long', word_count: 1400, blocks: [
    { kind: 'paragraph', text: 'x'.repeat(650) }, heading, { kind: 'paragraph', text: 'x'.repeat(743) },
  ] };
  const selected = { ...fixture, chapters: [long, ...peers] };
  const suggestion = suggestStudioChapterBalance(selected, long);
  expect(suggestion).toMatchObject({ firstRightIndex: 1, chapterSize: 1400, peerMedian: 600 });
  expect(suggestion?.firstRightBlock).toBe(heading);
  expect(suggestStudioChapterBalance(selected, peers[0])).toBeNull();
  const ambiguous: ChapterDto = { ...long, word_count: 1500, blocks: [
    { kind: 'paragraph', text: 'x'.repeat(680) }, { ...heading, text: 'A' },
    { kind: 'paragraph', text: 'x'.repeat(139) }, { ...heading, text: 'B' }, { kind: 'paragraph', text: 'x'.repeat(679) },
  ] };
  expect(suggestStudioChapterBalance({ ...selected, chapters: [ambiguous, ...peers] }, ambiguous)).toBeNull();
  expect(suggestStudioChapterBalance({ ...selected, chapters: [long, ...peers.slice(0, 3)] }, long)).toBeNull();
  expect(suggestStudioChapterBalance(selected, { ...long })).toBeNull();
});

it('inserts an exactly named empty chapter at the selected object, with a new stable ID and unchanged counts', () => {
  const newId = 'chapter-' + 'a'.repeat(32);
  const request = { after: chapter, newId, title: '  Author chapter  ' };
  const plan = prepareStudioChapterInsertion(fixture, request)!;
  expect(plan.position).toBe(2);
  expect(plan.next.chapters.map(ch => ch.id)).toEqual([chapter.id, newId, other.id]);
  expect(plan.inserted).toEqual({ id: newId, title: 'Author chapter', blocks: [], word_count: 0 });
  expect(plan.next.chapters[0]).toBe(chapter);
  expect(plan.next.chapters[2]).toBe(other);
  expect(plan.next.total_blocks).toBe(fixture.total_blocks);
  expect(plan.next.word_count).toBe(fixture.word_count);
  expect(prepareStudioChapterInsertion(fixture, { ...request, title: '  ' })).toBeNull();
  expect(prepareStudioChapterInsertion(fixture, { ...request, after: { ...chapter } })).toBeNull();
  expect(prepareStudioChapterInsertion({ ...fixture, chapters: [chapter, { ...other, id: newId }] }, request)).toBeNull();
});

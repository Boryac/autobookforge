import type { BlockDto, BookAst, ChapterDto } from '../types';

export type ChapterSplitRequest = {
  chapterId: string;
  firstRightIndex: number;
  firstRightBlock: BlockDto;
  newTitle: string;
};

export type ChapterSplitPlan = {
  next: BookAst;
  left: ChapterDto;
  right: ChapterDto;
};

const MAX_CHAPTERS = 1000;
const MAX_BLOCKS = 10_000;
const MAX_UNITS = 1_000_000;

export function prepareStudioChapterSplit(source: BookAst, request: ChapterSplitRequest): ChapterSplitPlan | null {
  const { chapterId, firstRightIndex, firstRightBlock } = request;
  const title = request.newTitle.trim();
  if (!title || title.length > 240 || /[\u0000-\u001f\u007f]/.test(title) ||
      source.chapters.length >= MAX_CHAPTERS || !Number.isSafeInteger(firstRightIndex) || firstRightIndex < 1)
    return null;
  const ids = new Set<string>();
  let ci = -1;
  for (let i = 0; i < source.chapters.length; i++) {
    const id = source.chapters[i].id;
    if (!id.trim() || ids.has(id)) return null;
    ids.add(id);
    if (id === chapterId) ci = i;
  }
  if (ci < 0) return null;
  const chapter = source.chapters[ci];
  const blockCount = chapter.blocks.length;
  if (blockCount > MAX_BLOCKS || firstRightIndex >= blockCount || chapter.blocks[firstRightIndex] !== firstRightBlock)
    return null;

  let units = 0, leftCount = 0, rightCount = 0;
  for (const [index, block] of chapter.blocks.entries()) {
    if ((units += block.text.length) > MAX_UNITS) return null;
    let count = 0;
    for (const _ of block.text) count++;
    if (index < firstRightIndex) leftCount += count;
    else rightCount += count;
  }
  if (leftCount + rightCount !== chapter.word_count) return null;

  let serial = 1;
  while (ids.has('chapter-split-' + serial)) serial++;
  const left: ChapterDto = { ...chapter, blocks: chapter.blocks.slice(0, firstRightIndex), word_count: leftCount };
  const right: ChapterDto = {
    id: 'chapter-split-' + serial, title, blocks: chapter.blocks.slice(firstRightIndex), word_count: rightCount,
  };
  const chapters = source.chapters.slice();
  chapters.splice(ci, 1, left, right);
  return { left, right, next: { ...source, chapters } };
}

export type ChapterMergeRequest = { leftId: string; rightChapter: ChapterDto; keepRightTitleAsHeading: true };
export type ChapterMergePlan = { next: BookAst; left: ChapterDto; right: ChapterDto; heading: BlockDto };

export function prepareStudioChapterMerge(source: BookAst, request: ChapterMergeRequest): ChapterMergePlan | null {
  const { leftId, rightChapter: right, keepRightTitleAsHeading } = request;
  if (keepRightTitleAsHeading !== true || source.chapters.length < 2 || source.chapters.length > MAX_CHAPTERS ||
      !right.title.trim() || right.title.length > 240 || /[\u0000-\u001f\u007f]/.test(right.title))
    return null;
  const ids = new Set<string>();
  let ci = -1;
  for (let i = 0; i < source.chapters.length; i++) {
    const id = source.chapters[i].id;
    if (!id.trim() || ids.has(id)) return null;
    ids.add(id);
    if (id === leftId) ci = i;
  }
  if (ci < 0 || source.chapters[ci + 1] !== right) return null;
  const left = source.chapters[ci];
  if (left.blocks.length + right.blocks.length + 1 > MAX_BLOCKS) return null;
  let headingCount = 0, units = right.title.length;
  for (const _ of right.title) headingCount++;
  for (const chapter of [left, right]) {
    let count = 0;
    for (const block of chapter.blocks) {
      if ((units += block.text.length) > MAX_UNITS) return null;
      for (const _ of block.text) count++;
    }
    if (count !== chapter.word_count) return null;
  }
  const heading: BlockDto = { kind: 'heading', level: 2, text: right.title };
  const merged: ChapterDto = { ...left, blocks: [...left.blocks, heading, ...right.blocks],
    word_count: left.word_count + right.word_count + headingCount };
  const chapters = source.chapters.slice();
  chapters.splice(ci, 2, merged);
  return { left, right, heading, next: { ...source, chapters, total_blocks: source.total_blocks + 1,
    word_count: source.word_count + headingCount } };
}

export type StudioSplitSuggestion = {
  firstRightIndex: number;
  firstRightBlock: BlockDto;
  chapterSize: number;
  peerMedian: number;
};

export function suggestStudioChapterBalance(source: BookAst, selected: ChapterDto): StudioSplitSuggestion | null {
  if (source.chapters.length < 5 || source.chapters.length >= MAX_CHAPTERS ||
      selected.blocks.length < 2 || selected.blocks.length > MAX_BLOCKS || !source.chapters.includes(selected)) return null;
  const ids = new Set<string>();
  const peers: number[] = [];
  for (const chapter of source.chapters) {
    if (!chapter.id.trim() || ids.has(chapter.id)) return null;
    ids.add(chapter.id);
    if (chapter !== selected && Number.isSafeInteger(chapter.word_count) && chapter.word_count > 0)
      peers.push(chapter.word_count);
  }
  if (peers.length < 4 || !Number.isSafeInteger(selected.word_count)) return null;
  peers.sort((a, b) => a - b);
  const halfway = Math.floor(peers.length / 2);
  const median = peers.length % 2 ? peers[halfway] : (peers[halfway - 1] + peers[halfway]) / 2;
  const lower = peers[Math.floor((peers.length - 1) * .25)];
  const upper = peers[Math.ceil((peers.length - 1) * .75)];
  const total = selected.word_count;
  if (upper > lower * 2 || total < Math.max(800, median * 1.8)) return null;

  let used = 0, seen = 0;
  let best: { index: number; distance: number } | undefined;
  let nextDistance = Infinity;
  const partMinimum = Math.max(total * .3, median * .55);
  for (const [index, block] of selected.blocks.entries()) {
    if ((used += block.text.length) > MAX_UNITS) return null;
    if (index > 0 && block.kind === 'heading' && block.text.trim() && seen >= partMinimum && total - seen >= partMinimum) {
      const distance = Math.abs(seen - total / 2);
      if (!best || distance < best.distance) {
        nextDistance = best?.distance ?? Infinity;
        best = { index, distance };
      } else nextDistance = Math.min(nextDistance, distance);
    }
    for (const _ of block.text) seen++;
  }
  if (seen !== total || !best || nextDistance - best.distance < Math.max(64, total * .07)) return null;
  return { firstRightIndex: best.index, firstRightBlock: selected.blocks[best.index],
    chapterSize: total, peerMedian: median };
}

export type ChapterInsertionRequest = { after: ChapterDto; newId: string; title: string };
export type ChapterInsertionPlan = { next: BookAst; inserted: ChapterDto; position: number };

export function prepareStudioChapterInsertion(source: BookAst, request: ChapterInsertionRequest): ChapterInsertionPlan | null {
  const title = request.title.trim();
  if (source.chapters.length >= MAX_CHAPTERS || !/^chapter-[0-9a-f]{32}$/.test(request.newId) ||
      !title || title.length > 240 || /[\u0000-\u001f\u007f]/.test(title)) return null;
  const ids = new Set<string>();
  let index = -1;
  for (const [i, chapter] of source.chapters.entries()) {
    if (!chapter.id.trim() || chapter.id === request.newId || ids.has(chapter.id)) return null;
    ids.add(chapter.id);
    if (chapter === request.after) index = i;
  }
  if (index < 0) return null;
  const inserted: ChapterDto = { id: request.newId, title, blocks: [], word_count: 0 };
  const chapters = source.chapters.slice();
  chapters.splice(index + 1, 0, inserted);
  return { next: { ...source, chapters }, inserted, position: index + 2 };
}

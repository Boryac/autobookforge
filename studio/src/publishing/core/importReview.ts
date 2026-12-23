import type { BookAst, ChapterDto } from '../types';

export interface ImportReview {
  title: string;
  author: string;
  rights: string;
  chapters: Record<string, string>;
  chapterOrder?: readonly string[];
  omitSourceEdition?: boolean;
  draftLanguage?: string;
}

/** Validate an explicit modern language tag without rewriting an inherited declaration. */
export function isDraftLanguageTag(tag: string): boolean {
  if (tag.length > 63 || !/^[A-Za-z0-9]+(?:-[A-Za-z0-9]+)*$/.test(tag)) return false;
  try {
    return Intl.getCanonicalLocales(tag).length === 1;
  } catch {
    return false;
  }
}

export function supportedImportPath(path: string): boolean {
  return /\.(?:txt|text|md|markdown|epub)$/i.test(path.trim());
}

export function importChapterIssues(parsed: BookAst) {
  const ids = new Map<string, number>();
  for (const { id } of parsed.chapters) {
    const key = id.trim();
    if (key) ids.set(key, (ids.get(key) ?? 0) + 1);
  }
  const groups = {
    blankId: { total: 0, indices: [] as number[] },
    duplicateId: { total: 0, indices: [] as number[] },
    empty: { total: 0, indices: [] as number[] },
  };
  function add(group: typeof groups.blankId, index: number) {
    group.total++;
    if (group.indices.length < 24) group.indices.push(index);
  }
  parsed.chapters.forEach((chapter, index) => {
    const id = chapter.id.trim();
    if (!id) add(groups.blankId, index);
    else if ((ids.get(id) ?? 0) > 1) add(groups.duplicateId, index);
    if (!chapter.blocks.length) add(groups.empty, index);
  });
  return groups;
}

export function uniqueImportChapterIds(parsed: BookAst): boolean {
  const { blankId, duplicateId } = importChapterIssues(parsed);
  return !blankId.total && !duplicateId.total;
}

export function chapterImportPreview(chapter: ChapterDto) {
  const snippets = chapter.blocks.slice(0, 3).map(({ text }) => {
    const clipped = text.length > 240;
    return { text: clipped ? text.slice(0, 240).replace(/[\uD800-\uDBFF]$/, '') : text, clipped };
  });
  return { snippets, total: chapter.blocks.length, partial: chapter.blocks.length > snippets.length || snippets.some(item => item.clipped) };
}

export function importReview(parsed: BookAst): ImportReview {
  return {
    title: parsed.title,
    author: parsed.author ?? '',
    rights: parsed.rights ?? '',
    chapters: Object.fromEntries(parsed.chapters.map(chapter => [chapter.id, chapter.title])),
  };
}

/** Return original source positions in the explicitly reviewed draft order. */
export function reviewedChapterIndices(parsed: BookAst, draft: ImportReview): number[] {
  if (!draft.chapterOrder) return parsed.chapters.map((_, index) => index);
  const byId = new Map(parsed.chapters.map(({ id }, index) => [id, index]));
  if (!uniqueImportChapterIds(parsed) || parsed.studio_volumes?.length ||
      draft.chapterOrder.length !== byId.size || new Set(draft.chapterOrder).size !== byId.size) {
    throw new Error('IMPORT_CHAPTER_ORDER_INVALID');
  }
  return draft.chapterOrder.map(id => {
    const sourceIndex = byId.get(id);
    if (sourceIndex === undefined) throw new Error('IMPORT_CHAPTER_ORDER_INVALID');
    return sourceIndex;
  });
}

export function moveReviewedChapter(parsed: BookAst, draft: ImportReview, sourceIndex: number, direction: -1 | 1): ImportReview {
  if (!uniqueImportChapterIds(parsed) || parsed.studio_volumes?.length) return draft;
  const order = reviewedChapterIndices(parsed, draft);
  const index = order.indexOf(sourceIndex);
  const target = index + direction;
  if (index < 0 || target < 0 || target >= order.length) return draft;
  [order[index], order[target]] = [order[target], order[index]];
  return {
    ...draft,
    chapterOrder: order.every((i, index) => i === index) ? undefined : order.map(i => parsed.chapters[i].id),
  };
}

/** Move the selected original chapter to an explicit final position (one-based). */
export function moveReviewedChapterToPosition(
  parsed: BookAst, draft: ImportReview, sourceIndex: number, position: number,
): ImportReview {
  if (!Number.isSafeInteger(position) || position < 1 || position > parsed.chapters.length
      || parsed.studio_volumes?.length || !uniqueImportChapterIds(parsed)) return draft;
  const order = reviewedChapterIndices(parsed, draft);
  const index = order.indexOf(sourceIndex);
  const target = position - 1;
  if (index < 0 || index === target) return draft;
  order.splice(index, 1);
  order.splice(target, 0, sourceIndex);
  return {
    ...draft,
    chapterOrder: order.every((i, index) => i === index) ? undefined : order.map(i => parsed.chapters[i].id),
  };
}

/** Never change the parsed source, IDs, or bodies while correcting metadata and explicit draft order. */
export function applyImportReview(parsed: BookAst, draft: ImportReview): BookAst {
  if (!uniqueImportChapterIds(parsed)) throw new Error('CHAPTER_IDENTITY_AMBIGUOUS');
  const title = draft.title.trim();
  if (!title || parsed.chapters.length === 0) throw new Error('BOOK_TITLE_OR_CHAPTERS_MISSING');
  const chapters = reviewedChapterIndices(parsed, draft).map(index => {
    const chapter = parsed.chapters[index];
    const title = (draft.chapters[chapter.id] ?? chapter.title).trim();
    if (!title) throw new Error('CHAPTER_TITLE_MISSING');
    return { ...chapter, title };
  });
  const reviewed = { ...parsed, title, author: draft.author.trim() || undefined, rights: draft.rights.trim() || undefined, chapters };
  const tag = draft.draftLanguage?.trim();
  if (parsed.source_kind === 'epub' && tag) {
    if (!isDraftLanguageTag(tag)) throw new Error('IMPORT_DRAFT_LANGUAGE_INVALID');
    reviewed.language = tag;
  }
  if (parsed.source_kind === 'epub' && draft.omitSourceEdition === true) {
    delete reviewed.publisher;
    delete reviewed.isbn;
    delete reviewed.publish_date;
  }
  return reviewed;
}

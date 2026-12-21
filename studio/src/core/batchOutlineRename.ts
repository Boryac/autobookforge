import type { ChapterDto, ChapterRenameEntry } from '../types';

export const MAX_RENAME_BATCH = 200;
export const DEFAULT_RENAME_PATTERN = '{n}. {title}';
const encoder = new TextEncoder();

function validTitle(title: string): boolean {
  return !!title && title.trim() === title && encoder.encode(title).length <= 512 && !/[\u0000-\u001f\u007f-\u009f]/.test(title);
}

export function planBatchRename(chapters: ChapterDto[], selected: Set<string>, pattern: string): ChapterRenameEntry[] {
  if (!pattern.trim() || pattern.length > 240 || /[{}]/.test(pattern.replace(/\{(?:n|title)\}/g, '')) || !/\{(?:n|title)\}/.test(pattern)) {
    throw new Error('pattern');
  }
  if (selected.size < 2 || selected.size > MAX_RENAME_BATCH) throw new Error('selection');
  const targets = chapters.filter(chapter => selected.has(chapter.id));
  if (targets.length !== selected.size) throw new Error('selection');
  const entries = targets.map<ChapterRenameEntry>((chapter, i) => ({
    chapter_id: chapter.id,
    expected_title: chapter.title,
    title: pattern.replace(/\{(n|title)\}/g, (_, token: string) => token === 'n' ? String(i + 1) : chapter.title).trim(),
  }));
  validateRenameEntries(chapters, entries);
  return entries;
}

export function validateRenameEntries(chapters: ChapterDto[], entries: ChapterRenameEntry[]): void {
  if (entries.length < 2 || entries.length > MAX_RENAME_BATCH) throw new Error('selection');
  const byId = new Map(chapters.map(chapter => [chapter.id, chapter.title]));
  if (byId.has('') || byId.size !== chapters.length || new Set(entries.map(row => row.chapter_id)).size !== entries.length) throw new Error('selection');
  for (const row of entries) {
    if (!byId.has(row.chapter_id) || byId.get(row.chapter_id) !== row.expected_title) throw new Error('stale');
    if (!validTitle(row.title)) throw new Error('title');
  }
  if (entries.every(row => row.title === row.expected_title)) throw new Error('unchanged');
}


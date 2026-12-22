import type { BlockDto } from '../types';

export const READER_PREVIEW_ROWS = 32;
export const READER_PREVIEW_UNITS = 8192;
export interface ReaderPosition { index: number; offset: number; translation: boolean }
export const READER_PREVIEW_START: ReaderPosition = { index: 0, offset: 0, translation: false };
export interface ReaderPreviewRow extends ReaderPosition { block: BlockDto; text: string }

function safeEnd(text: string, end: number): number {
  if (end >= text.length || end === 0) return end;
  const left = text.charCodeAt(end - 1);
  const right = text.charCodeAt(end);
  return (left >= 0xd800 && left <= 0xdbff && right >= 0xdc00 && right <= 0xdfff)
    || (left === 13 && right === 10) ? end - 1 : end;
}

/** One identical, bounded slice for all panes. The next cursor addresses raw source, never a device pixel. */
export function readerPreviewWindow(blocks: readonly BlockDto[], start: ReaderPosition, bilingual: boolean) {
  const rows: ReaderPreviewRow[] = [];
  let remaining = READER_PREVIEW_UNITS;
  let current = start;
  while (current.index < blocks.length && rows.length < READER_PREVIEW_ROWS && remaining > 0) {
    const block = blocks[current.index];
    const text = current.translation ? block.translation ?? '' : block.text;
    const end = safeEnd(text, Math.min(text.length, current.offset + remaining));
    if (end === current.offset && current.offset < text.length) break;
    rows.push({ ...current, block, text: text.slice(current.offset, end) });
    remaining -= end - current.offset;
    if (end < text.length) current = { ...current, offset: end };
    else if (!current.translation && bilingual && block.translation) current = { index: current.index, translation: true, offset: 0 };
    else current = { index: current.index + 1, translation: false, offset: 0 };
  }
  return { rows, next: current.index < blocks.length ? current : undefined };
}

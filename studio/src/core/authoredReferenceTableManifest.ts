import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_REFERENCE_TABLE_MANIFEST_BYTES = 16 * 1024;
type Cells = [string, string];
export type StudioReferenceTableManifest = { chapter_index: 0; caption: string; header: Cells; rows: Cells[] };

function exactCells(text: string, limit: number): Cells | null {
  const cells = text.split(' | ');
  if (cells.length !== 2 || cells.some(cell => cell.includes('|') || !validAuthoredManifestLine(cell, limit))) return null;
  return [cells[0], cells[1]];
}

export function prepareReferenceTableManifest(lines: readonly string[], start: number, count: number): StudioReferenceTableManifest | null {
  if (!Number.isInteger(start) || !Number.isInteger(count) || start < 0 || count < 1 || count > 8 ||
      start + count + 2 > lines.length) return null;
  const expected = lines.slice(start, start + count + 2);
  const caption = expected[0], header = exactCells(expected[1], 64);
  if (!header || caption.includes('|') || !validAuthoredManifestLine(caption, 120)) return null;
  const rows: Cells[] = [];
  for (const text of expected.slice(2)) {
    const row = exactCells(text, 160);
    if (!row) return null;
    rows.push(row);
  }
  let matches = 0;
  for (let index = 0; index <= lines.length - expected.length; index++) {
    if (expected.every((word, offset) => lines[index + offset] === word) && ++matches > 1) return null;
  }
  return matches === 1 ? { chapter_index: 0, caption, header, rows } : null;
}

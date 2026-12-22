import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_SYSTEM_PANEL_BYTES = 12 * 1024;
export type StudioSystemPanelManifest = { chapter_index: number; chapter_title: string; title: string; rows: string[] };

function uniqueStart(lines: readonly string[], expected: readonly string[]): number {
  let position = -1;
  for (let start = 0; start <= lines.length - expected.length; start++) {
    if (!expected.every((line, index) => lines[start + index] === line)) continue;
    if (position !== -1) return -1;
    position = start;
  }
  return position;
}

export function prepareSystemPanelManifest(lines: readonly string[], original: readonly string[], index: number,
  chapterTitle: string, start: number, count: number): StudioSystemPanelManifest | null {
  if (!Number.isSafeInteger(index) || index < 0 || !validAuthoredManifestLine(chapterTitle, 90) ||
      !Number.isInteger(start) || !Number.isInteger(count) || start < 0 || count < 1 || count > 8 ||
      start + count + 1 > lines.length) return null;
  const expected = lines.slice(start, start + count + 1);
  const [title, ...rows] = expected;
  if (!validAuthoredManifestLine(title, 100) || !rows.every(row => validAuthoredManifestLine(row, 320)) ||
      uniqueStart(lines, expected) !== start || uniqueStart(original, expected) < 0) return null;
  const manifest = { chapter_index: index, chapter_title: chapterTitle, title, rows };
  return new TextEncoder().encode(JSON.stringify(manifest, null, 2) + '\n').byteLength <= MAX_SYSTEM_PANEL_BYTES ? manifest : null;
}

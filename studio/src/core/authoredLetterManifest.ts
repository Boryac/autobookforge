import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_LETTER_MANIFEST_BYTES = 24 * 1024;
export type StudioLetterManifest = {
  chapter_index: 0;
  date: string;
  salutation: string;
  paragraphs: string[];
  signoff: string;
};

export function prepareLetterManifest(lines: readonly string[], start: number, count: number): StudioLetterManifest | null {
  // Current Studio bridge verifies exactly one original TXT chapter first.
  if (!Number.isInteger(start) || !Number.isInteger(count) || count < 1 || count > 4 ||
      start < 0 || start + count + 3 > lines.length) return null;
  const expected = lines.slice(start, start + count + 3);
  const [date, salutation] = expected, signoff = expected[expected.length - 1];
  const paragraphs = expected.slice(2, -1);
  if (!validAuthoredManifestLine(date, 100) || !validAuthoredManifestLine(salutation, 160) ||
      !validAuthoredManifestLine(signoff, 160) || !paragraphs.every(text => validAuthoredManifestLine(text, 850))) return null;
  let matches = 0;
  for (let index = 0; index <= lines.length - expected.length; index++) {
    if (expected.every((value, offset) => lines[index + offset] === value) && ++matches > 1) return null;
  }
  return matches === 1 ? { chapter_index: 0, date, salutation, paragraphs, signoff } : null;
}

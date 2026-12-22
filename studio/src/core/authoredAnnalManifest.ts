import { validAuthoredManifestLine } from './authoredSidenoteManifest';
export const MAX_ANNAL_MANIFEST_BYTES = 16 * 1024;
export type StudioAnnalManifest = { chapter_index: number; date: string; record: string; editorial_note: string };

export function prepareAnnalManifest(lines: readonly string[], start: number, chapterIndex = 0): StudioAnnalManifest | null {
  if (!Number.isSafeInteger(chapterIndex) || chapterIndex < 0 || !Number.isSafeInteger(start) ||
      start < 0 || start + 3 > lines.length) return null;
  const [date, record, editorial_note] = lines.slice(start, start + 3);
  if (![date, record, editorial_note].every(text => validAuthoredManifestLine(text, MAX_ANNAL_MANIFEST_BYTES))) return null;
  let matches = 0;
  for (let i = 0; i + 3 <= lines.length; i++) {
    if (lines[i] === date && lines[i + 1] === record && lines[i + 2] === editorial_note && ++matches > 1) return null;
  }
  const manifest = { chapter_index: chapterIndex, date, record, editorial_note };
  return new TextEncoder().encode(JSON.stringify(manifest, null, 2) + '\n').byteLength <= MAX_ANNAL_MANIFEST_BYTES ? manifest : null;
}

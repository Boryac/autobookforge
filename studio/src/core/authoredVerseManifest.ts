import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_VERSE_MANIFEST_BYTES = 16 * 1024;
export type StudioVerseManifest = { chapter_index: 0; stanzas: string[][] };

export function prepareVerseManifest(lines: readonly string[], start: number, counts: readonly number[]): StudioVerseManifest | null {
  if (!Number.isInteger(start) || start < 0 || counts.length < 1 || counts.length > 8 ||
      counts.some(count => !Number.isInteger(count) || count < 1 || count > 8)) return null;
  const total = counts.reduce((sum, count) => sum + count, 0);
  if (total < 2 || start + total > lines.length) return null;
  const expected = lines.slice(start, start + total);
  if (!expected.every(line => validAuthoredManifestLine(line, 1024))) return null;
  let matches = 0;
  for (let index = 0; index <= lines.length - total; index++) {
    if (expected.every((line, offset) => lines[index + offset] === line) && ++matches > 1) return null;
  }
  if (matches !== 1) return null;
  let offset = 0;
  const stanzas = counts.map(count => {
    const stanza = expected.slice(offset, offset + count);
    offset += count;
    return stanza;
  });
  const manifest: StudioVerseManifest = { chapter_index: 0, stanzas };
  return new TextEncoder().encode(JSON.stringify(manifest, null, 2) + '\n').byteLength <= MAX_VERSE_MANIFEST_BYTES ? manifest : null;
}

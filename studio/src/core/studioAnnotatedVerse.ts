import { validAuthoredManifestLine as line } from './authoredSidenoteManifest';
import type { StudioVerseManifest } from './authoredVerseManifest';

export function prepareAnnotatedVerseNote(rows: readonly string[], verse: StudioVerseManifest, index: number, label: string, note: string) {
  if (!Number.isInteger(index) || index < 0 || index >= rows.length) return null;
  const paragraph = rows[index];
  if (!line(paragraph, 4096) || !line(label, 40) || !line(note, 4096) ||
      rows.filter(row => row === paragraph).length !== 1 ||
      verse.stanzas.some(stanza => stanza.includes(paragraph))) return null;
  const result = { chapter_index: verse.chapter_index, paragraph, label, note };
  return new TextEncoder().encode(JSON.stringify(result, null, 2)).byteLength <= 16 * 1024 ? result : null;
}

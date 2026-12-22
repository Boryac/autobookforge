import { glossaryReference, type GlossaryRef } from './authoredGlossaryManifest';
import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const BIBLIOGRAPHY_MAX_BYTES = 48 * 1024;
export type StudioBibliographyEntry = { marker: string; reference: string; citations: GlossaryRef[] };

export function bibliographyCitation(rows: readonly string[][], marker: string, chapter: number, paragraphIndex: number): GlossaryRef | null {
  return validAuthoredManifestLine(marker, 48) ? glossaryReference(rows, marker, chapter, paragraphIndex) : null;
}

export function encodeBibliographyManifest(rows: readonly string[][], entries: readonly StudioBibliographyEntry[]): string | null {
  if (entries.length < 1 || entries.length > 12) return null;
  const markers = new Set<string>(), references = new Set<string>(), positions = new Set<string>();
  for (const { marker, reference, citations } of entries) {
    if (!validAuthoredManifestLine(marker, 48) || !validAuthoredManifestLine(reference, 1200) ||
        markers.has(marker) || references.has(reference) || citations.length < 1 || citations.length > 4) return null;
    markers.add(marker); references.add(reference);
    for (const cite of citations) {
      const idx = rows[cite.chapter_index]?.indexOf(cite.paragraph) ?? -1;
      if (!bibliographyCitation(rows, marker, cite.chapter_index, idx)) return null;
      const position = cite.chapter_index + ':' + idx;
      if (positions.has(position)) return null;
      positions.add(position);
    }
  }
  const manifest = { schema: 'autobookforge.authored-bibliography.v1',
    entries: entries.map(({ marker, reference, citations }) => ({ marker, reference,
      citations: citations.map(({ chapter_index, paragraph }) => ({ chapter_index, paragraph })),
    })),
  };
  const json = JSON.stringify(manifest, null, 2) + '\n';
  return new TextEncoder().encode(json).byteLength <= BIBLIOGRAPHY_MAX_BYTES ? json : null;
}

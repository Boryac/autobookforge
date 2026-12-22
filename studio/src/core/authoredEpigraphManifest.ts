import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_EPIGRAPH_MANIFEST_BYTES = 8 * 1024;
export type StudioEpigraphManifest = { chapter_index: 0; quote: string; attribution: string };

export function prepareEpigraphManifest(lines: readonly string[]): StudioEpigraphManifest | null {
  if (lines.length < 3) return null;
  const [quote, attribution] = lines;
  if (quote === attribution || !validAuthoredManifestLine(quote, 640) ||
      !validAuthoredManifestLine(attribution, 160)) return null;
  for (let index = 1; index < lines.length - 1; index++) {
    if (lines[index] === quote && lines[index + 1] === attribution) return null;
  }
  return { chapter_index: 0, quote, attribution };
}

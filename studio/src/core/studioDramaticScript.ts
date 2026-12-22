import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export type ScriptKind = 'speech' | 'direction';
type Role = { kind: 'speech'; cue: string; speech: string } | { kind: 'direction'; text: string };

export function prepareDramaticScript(rows: readonly string[], chapter: number, start: number, kinds: readonly ScriptKind[]) {
  if (!Number.isInteger(chapter) || chapter < 0 || !Number.isInteger(start) || start < 0 ||
      !kinds.length || kinds.length > 16 || !kinds.includes('speech')) return null;
  let next = start;
  const roles: Role[] = [];
  for (const kind of kinds) {
    const first = rows[next++];
    if (first === undefined || !validAuthoredManifestLine(first, 4096)) return null;
    if (kind === 'direction') roles.push({ kind, text: first });
    else if (kind === 'speech') {
      const speech = rows[next++];
      if (speech === undefined || !validAuthoredManifestLine(speech, 4096)) return null;
      roles.push({ kind, cue: first, speech });
    } else return null;
  }
  const excerpt = rows.slice(start, next);
  let matches = 0;
  for (let i = 0; i + excerpt.length <= rows.length; i++) {
    if (excerpt.every((row, j) => row === rows[i + j]) && ++matches > 1) return null;
  }
  const result = { chapter_index: chapter, roles };
  return matches === 1 && new TextEncoder().encode(JSON.stringify(result, null, 2)).byteLength <= 16 * 1024 ? result : null;
}

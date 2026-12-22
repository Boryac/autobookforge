import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_PROCEDURE_MANIFEST_BYTES = 16 * 1024;
export const PROCEDURE_STYLES = ['stepmanual', 'labworksheet'] as const;
export type ProcedureStyle = typeof PROCEDURE_STYLES[number];
export type StudioProcedureManifest = {
  chapter_index: number; title: string; preparation: string[]; steps: string[]; verification: string; caution?: string;
};

export function prepareProcedureManifest(lines: readonly string[], start: number, prep: number, count: number,
  withCaution: boolean, chapterIndex = 0): StudioProcedureManifest | null {
  if (!Number.isInteger(chapterIndex) || chapterIndex < 0 || !Number.isInteger(start) || !Number.isInteger(prep) || !Number.isInteger(count) || start < 0 ||
      prep < 0 || prep > 2 || count < 2 || count > 8 || start + prep + count + 2 + Number(withCaution) > lines.length) return null;
  const expected = lines.slice(start, start + prep + count + 2 + Number(withCaution));
  const [title, ...body] = expected;
  if (!validAuthoredManifestLine(title, 120) || !body.every(value => validAuthoredManifestLine(value, 320))) return null;
  let matches = 0;
  for (let index = 0; index <= lines.length - expected.length; index++) {
    if (expected.every((word, offset) => lines[index + offset] === word) && ++matches > 1) return null;
  }
  const manifest = { chapter_index: chapterIndex, title, preparation: body.slice(0, prep), steps: body.slice(prep, prep + count),
    verification: body[prep + count], ...(withCaution ? { caution: body[prep + count + 1] } : {}) };
  return matches === 1 && new TextEncoder().encode(JSON.stringify(manifest, null, 2) + '\n').byteLength <= MAX_PROCEDURE_MANIFEST_BYTES ? manifest : null;
}

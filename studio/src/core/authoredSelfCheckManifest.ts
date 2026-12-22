import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_SELF_CHECK_MANIFEST_BYTES = 16 * 1024;
export type StudioSelfCheckManifest = { chapter_index: 0; question: string; options: string[]; answer: string; explanation: string };

export function prepareSelfCheckManifest(lines: readonly string[], start: number, count: number): StudioSelfCheckManifest | null {
  if (!Number.isInteger(start) || !Number.isInteger(count) || count < 2 || count > 6 ||
      start < 0 || start + count + 3 > lines.length) return null;
  const expected = lines.slice(start, start + count + 3);
  const question = expected[0], options = expected.slice(1, 1 + count);
  const answer = expected[count + 1], explanation = expected[count + 2];
  if (!validAuthoredManifestLine(question, 320) || !validAuthoredManifestLine(explanation, 500) ||
      !options.every(option => validAuthoredManifestLine(option, 240)) || new Set(options).size !== count ||
      !options.includes(answer)) return null;
  let matches = 0;
  for (let index = 0; index <= lines.length - expected.length; index++) {
    if (expected.every((word, offset) => lines[index + offset] === word) && ++matches > 1) return null;
  }
  return matches === 1 ? { chapter_index: 0, question, options, answer, explanation } : null;
}

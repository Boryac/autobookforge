import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_SELF_CHECK_MANIFEST_BYTES = 16 * 1024;
export const SELF_CHECK_STYLES = ['literary', 'minimal', 'marginal', 'stepmanual', 'registryfolio', 'versefolio',
  'practicefolio', 'reviewworksheet'] as const;
export type SelfCheckStyle = typeof SELF_CHECK_STYLES[number];
export type StudioSelfCheckManifest = { chapter_index: number; question: string; options: string[]; answer: string; explanation: string };

export function prepareSelfCheckManifest(lines: readonly string[], start: number, count: number, chapterIndex = 0): StudioSelfCheckManifest | null {
  if (!Number.isInteger(chapterIndex) || chapterIndex < 0 || !Number.isInteger(start) || !Number.isInteger(count) || count < 2 || count > 6 ||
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
  const manifest = { chapter_index: chapterIndex, question, options, answer, explanation };
  return matches === 1 && new TextEncoder().encode(JSON.stringify(manifest, null, 2) + '\n').byteLength <= MAX_SELF_CHECK_MANIFEST_BYTES
    ? manifest : null;
}

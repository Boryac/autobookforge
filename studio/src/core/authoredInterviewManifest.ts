import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_INTERVIEW_MANIFEST_BYTES = 24 * 1024;
export type StudioInterviewManifest = { chapter_index: number; exchanges: { question: string; answer: string[] }[] };

export function prepareInterviewManifest(lines: readonly string[], start: number, counts: readonly number[], chapterIndex = 0): StudioInterviewManifest | null {
  if (!Number.isSafeInteger(chapterIndex) || chapterIndex < 0 || !Number.isInteger(start) || start < 0 || counts.length < 2 || counts.length > 4 ||
      counts.some(count => !Number.isInteger(count) || count < 1 || count > 3)) return null;
  let cursor = start;
  const exchanges: StudioInterviewManifest['exchanges'] = [], questions = new Set<string>();
  for (const count of counts) {
    if (cursor + 1 + count > lines.length) return null;
    const question = lines[cursor], answer = lines.slice(cursor + 1, cursor + 1 + count);
    if (!validAuthoredManifestLine(question, 360) || questions.has(question) ||
        !answer.every(text => validAuthoredManifestLine(text, 800))) return null;
    questions.add(question);
    exchanges.push({ question, answer });
    cursor += count + 1;
  }
  const expected = lines.slice(start, cursor);
  let matches = 0;
  for (let index = 0; index <= lines.length - expected.length; index++) {
    if (expected.every((word, offset) => lines[index + offset] === word) && ++matches > 1) return null;
  }
  const manifest: StudioInterviewManifest = { chapter_index: chapterIndex, exchanges };
  return matches === 1 && new TextEncoder().encode(JSON.stringify(manifest, null, 2) + '\n').byteLength <= MAX_INTERVIEW_MANIFEST_BYTES ?
    manifest : null;
}

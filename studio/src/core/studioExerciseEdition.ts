import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const EXERCISE_TXT_MAX = 128 * 1024;
export const EXERCISE_EDITIONS = ['student', 'answer', 'teacher'] as const;
export type ExerciseEdition = typeof EXERCISE_EDITIONS[number];
export type ExerciseItem = { question: string; answer: string; teacher?: string };

export function readStudioExerciseRows(raw: ArrayBuffer): string[] | null {
  if (!raw.byteLength || raw.byteLength > EXERCISE_TXT_MAX) return null;
  try {
    const text = new TextDecoder('utf-8', { fatal: true }).decode(raw);
    // A strict Studio subset: normal line ends, blank trim, and no ambiguous Unicode separators.
    if (/\r(?!\n)|[\x0b\x0c\x1c-\x1e\u0085\u2028\u2029\ufeff]/u.test(text)) return null;
    const rows = text.split(/\r?\n/).map(row => row.trim()).filter(Boolean);
    return rows.length >= 2 && rows.length <= 72 && rows.every(row => validAuthoredManifestLine(row, 1400)) ? rows : null;
  } catch { return null; }
}

export function prepareStudioExerciseEdition(rows: readonly string[], groups: readonly (2 | 3)[]) {
  if (groups.length < 1 || groups.length > 24 || groups.some(group => group !== 2 && group !== 3) ||
      groups.reduce<number>((count, group) => count + group, 0) !== rows.length ||
      !rows.every(row => validAuthoredManifestLine(row, 1400))) return null;
  const items: ExerciseItem[] = [];
  let index = 0;
  for (const count of groups) {
    items.push({ question: rows[index], answer: rows[index + 1], ...(count === 3 ? { teacher: rows[index + 2] } : {}) });
    index += count;
  }
  const questions = new Set(items.map(item => item.question)), answers = new Set(items.map(item => item.answer));
  if ([...questions].some(row => answers.has(row)) || items.some(({ teacher }) =>
    teacher !== undefined && (questions.has(teacher) || answers.has(teacher)))) return null;
  const json = JSON.stringify({ items }, null, 2);
  return new TextEncoder().encode(json).byteLength <= 64 * 1024 ? { items, json } : null;
}

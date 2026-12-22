import { validAuthoredManifestLine as line } from './authoredSidenoteManifest';

export const PARALLEL_STYLES = ['parallelfolio', 'interlinearfolio'] as const;
export type ParallelStyle = typeof PARALLEL_STYLES[number];
export type ParallelInput = { row: number; translation: string };
export type ParallelDetails = { source_lang: string; translation_lang: string; source_dir: string; translation_dir: string };

export function prepareStudioParallelText(rows: readonly string[], chapter: number, inputs: readonly ParallelInput[], details: ParallelDetails) {
  const tag = (value: string) => value.length <= 35 && /^[A-Za-z]{2,3}(?:-[A-Za-z0-9]{2,8})*(?![\s\S])/.test(value);
  const direction = (value: string) => value === 'ltr' || value === 'rtl';
  if (!Number.isInteger(chapter) || chapter < 0 || inputs.length < 1 || inputs.length > 16 ||
      !tag(details.source_lang) || !tag(details.translation_lang) || !direction(details.source_dir) || !direction(details.translation_dir)) return null;

  const used = new Set<number>(), pairs = [];
  for (const { row, translation } of inputs) {
    if (!Number.isInteger(row) || row < 0 || row + 1 >= rows.length || used.has(row) || used.has(row + 1)) return null;
    const source = rows[row];
    if (!line(source, 16 * 1024) || !line(translation, 16 * 1024) || rows[row + 1] !== translation) return null;
    let matches = 0;
    for (let i = 0; i + 1 < rows.length; i++) {
      if (rows[i] === source && rows[i + 1] === translation && ++matches > 1) return null;
    }
    if (matches !== 1) return null;
    used.add(row); used.add(row + 1);
    pairs.push({
      chapter_index: chapter, source, translation,
      source_lang: details.source_lang, translation_lang: details.translation_lang,
      source_dir: details.source_dir, translation_dir: details.translation_dir,
    });
  }
  const result = { pairs };
  return new TextEncoder().encode(JSON.stringify(result, null, 2)).byteLength <= 16 * 1024 ? result : null;
}

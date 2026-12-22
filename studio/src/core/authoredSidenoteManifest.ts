import type { BookAst, ChapterDto } from '../types';

export const MAX_SIDENOTE_TXT_BYTES = 256 * 1024;
export const validAuthoredManifestLine = (text: string, limit: number) =>
  text.length > 0 && text.trim() === text && [...text].length <= limit &&
  !/^[\s]|[\u0000-\u001f\u0085\u2028\u2029\ud800-\udfff\ufffe\uffff]/u.test(text);

export function verifySidenoteTxt(source: BookAst, chapter: ChapterDto, txt: string): string[] | null {
  if (source.source_kind !== 'txt' || source.chapters.length !== 1 || source.chapters[0] !== chapter ||
      !chapter.id.trim() || chapter.blocks.length < 2 || chapter.blocks.length > 500 ||
      chapter.blocks.some(block => block.kind !== 'paragraph' || !validAuthoredManifestLine(block.text, MAX_SIDENOTE_TXT_BYTES))) return null;
  // Accept blank separators and either LF or CRLF; never trim or rewrite visible lines.
  const lines = txt.split(/\r?\n/).filter(value => !/^[ \t]*$/.test(value));
  return lines.length === chapter.blocks.length && lines.every((value, index) => value === chapter.blocks[index].text)
    ? lines : null;
}

export function prepareSidenoteManifest(lines: readonly string[], index: number): {
  chapter_index: 0; paragraph: string; note: string;
} | null {
  if (!Number.isInteger(index) || index < 0 || index >= lines.length - 1) return null;
  const paragraph = lines[index], note = lines[index + 1];
  if (!validAuthoredManifestLine(paragraph, 800) || !validAuthoredManifestLine(note, 420) || paragraph === note) return null;
  let matches = 0;
  for (let i = 0; i < lines.length - 1; i++) {
    if (lines[i] === paragraph && lines[i + 1] === note) matches++;
  }
  return matches === 1 ? { chapter_index: 0, paragraph, note } : null;
}

export const MAX_GLOSSARY_MANIFEST_BYTES = 32 * 1024;
export type GlossaryRef = { chapter_index: number; paragraph: string };
export type GlossaryEntry = { term: string; definition: string; references: GlossaryRef[] };
export const GLOSSARY_CLI = 'autobookforge convert .\\manuscript.txt --format epub --authored-glossary .\\glossary.json --correct-level 0 --no-cover --font-embed none -o .\\glossary-preview';

function line(value: string, max: number) {
  return value.length > 0 && value.trim() === value && [...value].length <= max &&
    !/[\u0000-\u001f\u0085\u2028\u2029\ud800-\udfff\ufffe\uffff]/u.test(value);
}

export function glossaryReference(rows: readonly string[][], term: string, chapter: number, paragraphIndex: number): GlossaryRef | null {
  if (!Number.isSafeInteger(chapter) || chapter < 0 || !Number.isSafeInteger(paragraphIndex) ||
      paragraphIndex < 0 || !line(term, 80)) return null;
  const paragraphs = rows[chapter], paragraph = paragraphs?.[paragraphIndex];
  if (paragraph === undefined || !line(paragraph, 1800)) return null;
  const start = paragraph.indexOf(term);
  if (start < 0 || paragraph.indexOf(term, start + 1) >= 0 || paragraphs.filter(row => row === paragraph).length !== 1) return null;
  return { chapter_index: chapter, paragraph };
}

export function encodeAuthoredGlossary(rows: readonly string[][], entries: readonly GlossaryEntry[]): Uint8Array | null {
  if (entries.length < 1 || entries.length > 6) return null;
  const terms = new Set<string>(), locations = new Set<string>();
  for (const { term, definition, references } of entries) {
    if (!line(term, 80) || !line(definition, 800) || terms.has(term) || references.length < 1 || references.length > 3) return null;
    terms.add(term);
    for (const ref of references) {
      const row = rows[ref.chapter_index]?.indexOf(ref.paragraph) ?? -1;
      const verified = glossaryReference(rows, term, ref.chapter_index, row);
      const key = ref.chapter_index + ':' + row;
      if (!verified || locations.has(key)) return null;
      locations.add(key);
    }
  }
  const bytes = new TextEncoder().encode(JSON.stringify({ entries }, null, 2) + '\n');
  return bytes.byteLength <= MAX_GLOSSARY_MANIFEST_BYTES ? bytes : null;
}

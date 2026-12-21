import type { ChapterDto } from '../types';

const fullwidth = new Map([
  [',', '\uFF0C'], ['.', '\u3002'], [';', '\uFF1B'], [':', '\uFF1A'], ['!', '\uFF01'], ['?', '\uFF1F'],
]);
const han = /^\p{Script=Han}$/u;
const fenced = /^\s{0,3}(\x60{3,}|~{3,})(.*)$/;
const protectedText = /(?:[a-z][a-z\d+.-]*:\/\/|www\.|@|\x60|<[^>]*>|^\t|^ {4})/i;

interface Candidate { block: number; column: number; glyph: string; suggested: string; context: string }
type Review = { state: 'limited' } | { state: 'ready'; candidates: Candidate[] };

/** A conservative, read-only indication, not a rule for automatic rewriting. */
export function reviewPunctuation(chapter: ChapterDto): Review {
  if (chapter.blocks.length > 1000 || chapter.blocks.reduce((size, block) => size + block.text.length, 0) > 128_000) {
    return { state: 'limited' };
  }
  const candidates: Candidate[] = [];
  let fence: string | undefined;
  for (const [block, entry] of chapter.blocks.entries()) {
    const marker = fenced.exec(entry.text);
    if (marker) {
      if (!fence) fence = marker[1];
      else if (marker[1][0] === fence[0] && marker[1].length >= fence.length && !marker[2].trim()) fence = undefined;
      continue;
    }
    if (fence || entry.kind !== 'paragraph' || protectedText.test(entry.text)) continue;
    const chars = Array.from(entry.text);
    for (let i = 1; i < chars.length; i++) {
      const glyph = chars[i];
      const suggested = fullwidth.get(glyph);
      const next = chars[i + 1];
      if (!suggested || !han.test(chars[i - 1]) || (next && !han.test(next) && !/^\s$/u.test(next))) continue;
      if (candidates.length === 100) return { state: 'limited' };
      candidates.push({ block: block + 1, column: i + 1, glyph, suggested,
        context: chars.slice(Math.max(0, i - 18), i + 19).join('') });
    }
  }
  return { state: 'ready', candidates };
}

import type { ChapterDto } from '../types';

export const REPLACEMENT_CHARACTER = '\uFFFD';
export const MAX_ENCODING_FINDINGS = 100;
export const MAX_ENCODING_BLOCKS = 1000;
export const MAX_ENCODING_UTF16_UNITS = 128_000;

export interface EncodingFinding {
  block: number;
  /** 1-based Unicode code point column inside the block. */
  column: number;
  glyph: string;
  context: string;
  xmlCodePoint?: string;
}

export type EncodingReview =
  | { state: 'limited' }
  | { state: 'ready'; findings: EncodingFinding[] };

function forbiddenXmlCodePoint(glyph: string): string | undefined {
  const code = glyph.codePointAt(0);
  if (code === undefined ||
    !((code < 0x20 && code !== 0x09 && code !== 0x0a && code !== 0x0d) || code === 0xfffe || code === 0xffff)) {
    return undefined;
  }
  return 'U+' + code.toString(16).toUpperCase().padStart(4, '0');
}

/** 当前章节的只读提示：U+FFFD、XML 1.0 禁用控制字符与 U+FFFE/FFFF。 */
export function reviewEncoding(chapter: ChapterDto): EncodingReview {
  if (chapter.blocks.length > MAX_ENCODING_BLOCKS) return { state: 'limited' };

  let utf16Units = 0;
  for (const block of chapter.blocks) {
    utf16Units += block.text.length;
    if (utf16Units > MAX_ENCODING_UTF16_UNITS) return { state: 'limited' };
  }

  const findings: EncodingFinding[] = [];
  for (const [blockIndex, block] of chapter.blocks.entries()) {
    const chars = Array.from(block.text);
    for (let i = 0; i < chars.length; i += 1) {
      const xmlCodePoint = forbiddenXmlCodePoint(chars[i]);
      if (chars[i] !== REPLACEMENT_CHARACTER && !xmlCodePoint) continue;
      if (findings.length === MAX_ENCODING_FINDINGS) return { state: 'limited' };
      findings.push({
        block: blockIndex + 1,
        column: i + 1,
        glyph: xmlCodePoint ? '[' + xmlCodePoint + ']' : REPLACEMENT_CHARACTER,
        ...(xmlCodePoint ? { xmlCodePoint } : {}),
        context: chars.slice(Math.max(0, i - 18), i + 19).map(char => {
          const code = forbiddenXmlCodePoint(char);
          return code ? '[' + code + ']' : char;
        }).join(''),
      });
    }
  }
  return { state: 'ready', findings };
}

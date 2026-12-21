import type { BookAst } from '../types';

export interface ReplacementLocation {
  chapter: number;
  block: number;
  position: number;
  id: string;
  title: string;
  before: string;
  after: string;
}

export function findReplacementLocations(ast: BookAst) {
  let budget = 2_000_000;
  let blocks = 20_000;
  let total = 0;
  const locations: ReplacementLocation[] = [];
  for (const [chapterIndex, chapter] of ast.chapters.entries()) {
    if (--blocks < 0) return { limited: true as const };
    for (const [blockIndex, { text }] of chapter.blocks.entries()) {
      budget -= text.length;
      if (budget < 0 || --blocks < 0) return { limited: true as const };
      if (!text.includes('\uFFFD')) continue;
      let offset = 0;
      let position = 0;
      for (const symbol of text) {
        position++;
        if (symbol === '\uFFFD') {
          total++;
          if (locations.length < 20) locations.push({
            chapter: chapterIndex + 1, block: blockIndex + 1, position, id: chapter.id, title: chapter.title,
            before: text.slice(Math.max(0, offset - 32), offset).replace(/^[\uDC00-\uDFFF]/, ''),
            after: text.slice(offset + 1, offset + 33).replace(/[\uD800-\uDBFF]$/, ''),
          });
        }
        offset += symbol.length;
      }
    }
  }
  return { limited: false as const, total, locations };
}

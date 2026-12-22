import type { BookAst, BuildOptions } from '../types';

const MAX_BYTES = 2 * 1024 * 1024;
export const MAX_STUDIO_DRAFT_BYTES = MAX_BYTES;
const SETTINGS = ['preset', 'formats', 'base_font_size', 'vertical', 'enable_ruby', 'enable_bilingual',
  'palette', 'art_direction', 'cost_tier', 'emit_artwork'] as const;
type Settings = Pick<BuildOptions, typeof SETTINGS[number]>;
export type PortableStudioDraft = { ast: BookAst; options: Settings };

type Data = Record<string, unknown>;
function object(value: unknown, keys: readonly string[]): Data {
  if (!value || typeof value !== 'object' || Array.isArray(value) ||
      Object.keys(value).some(key => !keys.includes(key))) throw new Error('Unexpected draft fields');
  return value as Data;
}
const text = (x: unknown, n = 256): x is string => typeof x === 'string' && x.length <= n;
const count = (x: unknown, n = 10_000_000): x is number => typeof x === 'number' && Number.isSafeInteger(x) && x >= 0 && x <= n;
const includes = (x: unknown, values: readonly string[]) => typeof x === 'string' && values.includes(x);

function validate(root: unknown): PortableStudioDraft {
  const data = object(root, ['schema', 'ast', 'options']);
  if (data.schema !== 'autobookforge.studio-draft.v1') throw new Error('Unsupported Studio draft version');
  const ast = object(data.ast, ['title', 'author', 'language', 'chapters', 'total_blocks', 'word_count',
    'source_kind', 'source_encoding', 'encoding_confidence']);
  if (!text(ast.title, 1024) || (ast.author != null && !text(ast.author, 1024)) ||
      (ast.language != null && !text(ast.language, 35)) || !text(ast.source_kind, 32) ||
      (ast.source_encoding != null && !text(ast.source_encoding, 64)) ||
      (ast.encoding_confidence != null && (typeof ast.encoding_confidence !== 'number' ||
        !Number.isFinite(ast.encoding_confidence) || ast.encoding_confidence < 0 || ast.encoding_confidence > 1)) ||
      !count(ast.total_blocks, 10_000) || !count(ast.word_count) ||
      !Array.isArray(ast.chapters) || !ast.chapters.length || ast.chapters.length > 1000)
    throw new Error('Invalid draft manuscript');
  const ids = new Set<string>();
  let blocks = 0, units = 0;
  for (const value of ast.chapters) {
    const chapter = object(value, ['id', 'title', 'blocks', 'word_count']);
    if (!text(chapter.id) || !chapter.id.trim() || ids.has(chapter.id) || !text(chapter.title, 1024) ||
        !count(chapter.word_count) || !Array.isArray(chapter.blocks) || (blocks += chapter.blocks.length) > 10_000)
      throw new Error('Invalid draft chapter');
    ids.add(chapter.id);
    for (const value of chapter.blocks) {
      const block = object(value, ['kind', 'level', 'text']);
      if (!includes(block.kind, ['heading', 'paragraph', 'quote', 'separator']) ||
          (block.level != null && !count(block.level, 255)) ||
          !text(block.text, 100_000) || (units += block.text.length) > 500_000)
        throw new Error('Invalid draft block');
    }
  }
  const options = object(data.options, SETTINGS);
  if (!text(options.preset, 64) || !options.preset || !Array.isArray(options.formats) ||
      !options.formats.length || options.formats.length > 2 ||
      options.formats.some(format => !includes(format, ['epub', 'pdf'])) || new Set(options.formats).size !== options.formats.length ||
      (options.base_font_size !== null && (!count(options.base_font_size, 100) || options.base_font_size < 1)) ||
      !count(options.palette, 255) || (options.art_direction !== null && !text(options.art_direction, 64)) ||
      !includes(options.cost_tier, ['L0', 'L1', 'L2']) ||
      ['vertical', 'enable_ruby', 'enable_bilingual', 'emit_artwork']
        .some(key => typeof options[key] !== 'boolean'))
    throw new Error('Invalid draft options');
  return { ast: ast as unknown as BookAst, options: options as unknown as Settings };
}

export function saveStudioDraft(ast: BookAst, options: BuildOptions): string {
  const portable = Object.fromEntries(SETTINGS.map(key => [key, options[key]]));
  const data = { schema: 'autobookforge.studio-draft.v1', ast, options: portable };
  validate(data);
  const json = JSON.stringify(data);
  if (new TextEncoder().encode(json).length > MAX_BYTES) throw new Error('Studio draft is too large');
  return json;
}

export function parseStudioDraft(json: string): PortableStudioDraft {
  if (json.length > MAX_BYTES || new TextEncoder().encode(json).length > MAX_BYTES)
    throw new Error('Studio draft is too large');
  const parsed: unknown = JSON.parse(json);
  const stack: Array<Set<string> | null> = [];
  // JSON.parse validates syntax first. This bounded pass rejects repeated decoded keys.
  const tokens = /("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g;
  for (const part of json.matchAll(tokens)) {
    if (part[0] === '{') stack.push(new Set());
    else if (part[0] === '[') stack.push(null);
    else if (part[0] === '}' || part[0] === ']') stack.pop();
    else if (part[2]) {
      const keys = stack[stack.length - 1]!;
      const key: string = JSON.parse(part[1]);
      if (keys.has(key)) throw new Error('Duplicate Studio draft key');
      keys.add(key);
    }
    if (stack.length > 8) throw new Error('Studio draft nesting is too deep');
  }
  return validate(parsed);
}

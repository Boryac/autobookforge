import type { BookAst, ChapterDto } from '../types';

export const MAX_STUDIO_READER_SAMPLE_BYTES = 256 * 1024;
const MAX_CHAPTERS = 1000;
const MAX_BLOCKS = 1000;
const MAX_PARAGRAPH_CHARS = 20_000;
const MAX_TEXT_CHARS = 160_000;

function exactText(value: unknown, maxChars: number, field: string): string {
  if (typeof value !== 'string' || !value.length || value.length > maxChars) {
    throw new Error(field + '缺失或过长，无法导出试读。');
  }
  // Reader trims displayed strings. Refuse rather than silently change them.
  if (value.trim() !== value) {
    throw new Error(field + '的首尾空白会被阅读器删除，请明确调整后重试。');
  }
  for (const scalar of value) {
    const code = scalar.charCodeAt(0);
    if (scalar.length === 1 && code >= 0xd800 && code <= 0xdfff) {
      throw new Error(field + '含有无法完整显示的 Unicode 字符。');
    }
  }
  return value;
}

function exactChapter(ast: BookAst, chosenId: string): ChapterDto {
  if (typeof chosenId !== 'string' || !chosenId.trim() || ast.chapters.length > MAX_CHAPTERS) {
    throw new Error('请选择一个确定的章节，超出章节上限的书稿不导出。');
  }
  let selected: ChapterDto | undefined;
  for (const chapter of ast.chapters) {
    if (chapter.id !== chosenId) continue;
    if (selected) throw new Error('所选章节标识重复，无法导出试读。');
    selected = chapter;
  }
  if (!selected) throw new Error('所选章节不在当前书稿中，无法导出试读。');
  return selected;
}

function newSampleId(): string {
  try {
    return globalThis.crypto.randomUUID();
  } catch {
    throw new Error('当前环境无法生成独立试读标识，请在支持此功能的 Studio 中重试。');
  }
}

/** Prepare bounded Reader catalog v1 JSON, with no I/O or approval side effects. */
export function buildStudioReaderSample(ast: BookAst, chosenId: string): string {
  const chapter = exactChapter(ast, chosenId);
  const title = exactText(ast.title, 180, '书名');
  const author = ast.author == null || ast.author === '' ? '未署名' : exactText(ast.author, 150, '作者');
  const chapterTitle = exactText(chapter.title, 200, '章名');
  if (chapter.blocks.length > MAX_BLOCKS) throw new Error('所选章节块数超出试读上限。');

  let chars = title.length + author.length + chapterTitle.length;
  const paragraphs: string[] = [];
  const headingLevels: Record<number, 2 | 3> = {};
  for (const block of chapter.blocks) {
    if (block.kind === 'separator') continue;
    if (block.kind !== 'paragraph' && block.kind !== 'quote' && block.kind !== 'heading') {
      throw new Error('所选章节含有此文本试读不支持的块。');
    }
    const text = exactText(block.text, MAX_PARAGRAPH_CHARS, '正文块');
    chars += text.length;
    if (chars > MAX_TEXT_CHARS) throw new Error('所选章节总文字超出试读上限。');
    paragraphs.push(text);
    if (block.kind === 'heading' && (block.level === 2 || block.level === 3)) {
      headingLevels[paragraphs.length] = block.level;
    }
  }
  if (!paragraphs.length) throw new Error('所选章节没有可导出的文本。');

  const sampleId = newSampleId();
  const json = JSON.stringify({
    version: 1,
    authors: [{ id: 'sample-author', name: author }],
    works: [{
      id: `work-${sampleId}`, title, author: 'sample-author',
      editions: [{
        id: `edition-${sampleId}`, label: '本地单章文本试读', format: 'web', sample: true,
        chapters: [{
          id: `chapter-${sampleId}`, title: chapterTitle, paragraphs,
          ...(Object.keys(headingLevels).length ? { heading_levels: headingLevels } : {}),
        }],
      }],
    }],
  });
  if (new TextEncoder().encode(json).byteLength > MAX_STUDIO_READER_SAMPLE_BYTES) {
    throw new Error('所选章节编码后字节数超出试读上限。');
  }
  return json;
}

import { expect, it, vi } from 'vitest';
import type { BookAst, BlockDto } from '../types';
import { buildStudioReaderSample } from './studioReaderSample';
// @ts-expect-error Reader catalog is a native ESM module without TypeScript declarations.
import { parseReaderInput } from '../../../web/reader/catalog.mjs';

const selected = '第二章';
function manuscript(blocks: BlockDto[] = [
  { kind: 'heading', level: 2, text: '观察 ＜原样＞' },
  { kind: 'paragraph', text: '正文 <tag>& "引号" 🦉。' },
  { kind: 'separator', text: 'SEPARATOR_SECRET' },
  { kind: 'heading', level: 3, text: '记录\r\n下一行' },
  { kind: 'quote', text: '原话：照录。' },
  { kind: 'heading', level: 4, text: '作为普通行' },
  { kind: 'heading', level: 2.5, text: '无有效层级' },
]): BookAst & { source_path: string; private_notes: string[] } {
  return {
    title: '河口笔记', author: '作者', source_kind: 'markdown', source_path: 'PRIVATE_SOURCE_PATH',
    private_notes: ['PRIVATE_NOTE'], source_encoding: 'PRIVATE_ENCODING', word_count: 50, total_blocks: 4,
    chapters: [
      { id: 'other', title: 'UNSELECTED_TITLE', word_count: 6,
        blocks: [{ kind: 'paragraph', text: 'UNSELECTED_BODY' }] },
      { id: selected, title: '岸边', word_count: 30, blocks },
    ],
  };
}

it('emits only the selected text and exact usable heading positions through the actual Reader parser', () => {
  const source = manuscript();
  const prior = JSON.stringify(source);
  const json = buildStudioReaderSample(source, selected);
  const raw = JSON.parse(json);
  expect(raw).toMatchObject({ version: 1 });
  expect(raw.works[0].editions).toHaveLength(1);
  const edition = parseReaderInput(raw).works[0].editions[0];
  expect(edition.sample).toBe(true);
  expect(edition.chapters).toHaveLength(1);
  expect(edition.chapters[0]).toMatchObject({
    id: raw.works[0].editions[0].chapters[0].id,
    title: '岸边',
    paragraphs: ['观察 ＜原样＞', '正文 <tag>& "引号" 🦉。', '记录\r\n下一行', '原话：照录。', '作为普通行', '无有效层级'],
    heading_levels: { 1: 2, 3: 3 },
  });
  expect(json).not.toMatch(/PRIVATE_|UNSELECTED_|SEPARATOR_SECRET|source_encoding|第二章/);
  expect(JSON.stringify(source)).toBe(prior);
});

it('fails closed on absent, ambiguous or inexact selection instead of choosing another chapter', () => {
  const source = manuscript();
  expect(() => buildStudioReaderSample(source, '')).toThrow();
  expect(() => buildStudioReaderSample(source, selected + ' ')).toThrow();
  source.chapters.push({ ...source.chapters[1] });
  expect(() => buildStudioReaderSample(source, selected)).toThrow();
});

it('refuses whitespace the Reader would silently trim, unsupported content and empty excerpts', () => {
  expect(() => buildStudioReaderSample(manuscript([{ kind: 'paragraph', text: '  不要去掉首尾空白 ' }]), selected)).toThrow();
  expect(() => buildStudioReaderSample(manuscript([{ kind: 'image', text: 'non-text' } as unknown as BlockDto]), selected)).toThrow();
  expect(() => buildStudioReaderSample(manuscript([{ kind: 'separator', text: '' }]), selected)).toThrow();
});

it('bounds blocks and encoded bytes without truncating a chapter', () => {
  const excessive = manuscript(Array.from({ length: 1001 }, () => ({ kind: 'separator' as const, text: '' })));
  expect(() => buildStudioReaderSample(excessive, selected)).toThrow();
  const manyEscapes = manuscript(Array.from({ length: 7 }, () => ({ kind: 'paragraph' as const, text: '"'.repeat(20_000) })));
  expect(() => buildStudioReaderSample(manyEscapes, selected)).toThrow('编码后字节数');
  const excessiveText = manuscript(Array.from({ length: 9 }, () => ({ kind: 'paragraph' as const, text: 'a'.repeat(20_000) })));
  expect(() => buildStudioReaderSample(excessiveText, selected)).toThrow('总文字');
  const validText = '雨'.repeat(20_000);
  const valid = buildStudioReaderSample(manuscript([{ kind: 'paragraph', text: validText }]), selected);
  expect(parseReaderInput(JSON.parse(valid)).works[0].editions[0].chapters[0].paragraphs[0]).toBe(validText);
});

it('keeps the saved sample coordinates stable while isolating independent preparations', () => {
  const source = manuscript();
  const first = buildStudioReaderSample(source, selected);
  const second = buildStudioReaderSample(source, selected);
  function coordinates(json: string) {
    const work = parseReaderInput(JSON.parse(json)).works[0];
    const edition = work.editions[0];
    return [work.id, edition.id, edition.chapters[0].id, 1];
  }
  const persisted = JSON.parse(first).works[0];
  expect(coordinates(first)).toEqual([persisted.id, persisted.editions[0].id, persisted.editions[0].chapters[0].id, 1]);
  expect(coordinates(first)).not.toEqual(coordinates(second));
  expect(coordinates(first)[1]).not.toBe(coordinates(second)[1]);
});

it('fails clearly without a platform sample identifier instead of using shared coordinates', () => {
  vi.stubGlobal('crypto', {});
  try {
    expect(() => buildStudioReaderSample(manuscript(), selected)).toThrow('无法生成独立试读标识');
  } finally {
    vi.unstubAllGlobals();
  }
});
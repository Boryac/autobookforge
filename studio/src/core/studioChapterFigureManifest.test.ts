import { expect, it } from 'vitest';
import { encodeAuthorFigureIndex, encodeChapterOpeners, type StudioOpener } from './studioChapterFigureManifest';
import { buildAuthoredPowerShell, buildFigureCollectionPowerShell } from './authoredPythonHandoff';

const titles = ['第一章 试读', '第二章 插图'];
const first: StudioOpener = { chapterIndex: 0, chapterTitle: titles[0], image: {
  name: 'one.png', sha256: 'a'.repeat(64), bytes: 100, pixels: 30,
}, alt: '低处的云', caption: '作者提供，低处的云' };
const second: StudioOpener = { ...first, chapterIndex: 1, chapterTitle: titles[1], image: {
  name: 'two.png', sha256: 'b'.repeat(64), bytes: 200, pixels: 50,
} };
const encode = (rows: StudioOpener[]) => encodeChapterOpeners(titles, rows);
it('writes actual single or sorted collection schema with only exact final chapter, metadata, PNG name and digest', () => {
  expect(JSON.parse(encode([first])!.json)).toEqual({
    chapter_index: 0, chapter_title: titles[0], placement: 'chapter_opener', png: 'one.png',
    sha256: 'a'.repeat(64), alt: first.alt, caption: first.caption,
  });
  const both = encode([second, first])!;
  expect(JSON.parse(both.json).schema).toBe('autobookforge.chapter-figures.v1');
  expect(JSON.parse(both.json).figures.map((row: { chapter_index: number }) => row.chapter_index)).toEqual([0,1]);
  expect(both.filenames).toEqual(['one.png','two.png']);
  const command = buildAuthoredPowerShell('original.txt', 'chapter-openers', 'literary', both.filenames);
  expect(command).toContain("--inline-figure './chapter-openers.json'");
  expect(command).toContain("'./one.png', './two.png'");
  expect(command).not.toContain('--stack-chapter-art');
});
it('refuses stale title/index, duplicate image or chapter, exceeded collection area and dangerous basename', () => {
  expect(encode([{ ...first, chapterTitle: titles[1] }])).toBeNull();
  expect(encode([first, { ...first }])).toBeNull();
  expect(encode([first, { ...second, image: { ...second.image, name: 'ONE.PNG' } }])).toBeNull();
  expect(encode([first, { ...second, image: { ...second.image, sha256: first.image.sha256 } }])).toBeNull();
  expect(encode([first, second].map(row => ({ ...row, image: { ...row.image, pixels: 12_000_001 } })))).toBeNull();
  expect(buildAuthoredPowerShell('original.txt', 'chapter-openers', 'literary', ['elsewhere/one.png'])).toBeNull();
});

it('preserves explicit mixed placements and emits only an ordered distinct index subset', () => {
  const anchor = '独一段原文。', body = [['甲正文。'], [anchor]], inline = { ...second, afterParagraph: anchor };
  const parsed = JSON.parse(encodeChapterOpeners(titles, [inline, first], body)!.json);
  expect(parsed.figures[0].placement).toBe('chapter_opener');
  expect(parsed.figures[1]).toEqual({ chapter_index: 1, after_paragraph: anchor, png: second.image.name,
    sha256: second.image.sha256, alt: second.alt, caption: second.caption });
  expect(encodeChapterOpeners(titles, [inline, first], [body[0], [anchor, anchor]])).toBeNull();
  expect(encodeChapterOpeners(titles, [inline, first], [body[0], ['已修改原文。']])).toBeNull();
  const extract = (selected: number[]) => encodeAuthorFigureIndex(titles, [inline, first], selected, body);
  expect(JSON.parse(extract([1])!)).toEqual({ schema: 'autobookforge.author-figure-index.v1', entries: [
    { chapter_index: 1, png_sha256: second.image.sha256, alt: second.alt, caption: second.caption },
  ] });
  expect(JSON.parse(extract([1, 0])!).entries.map((row: { chapter_index: number }) => row.chapter_index)).toEqual([0,1]);
  expect(extract([])).toBeNull();
  expect(extract([1,1])).toBeNull();
  expect(extract([2])).toBeNull();
  expect(encodeAuthorFigureIndex(titles, [first], [0], body)).toBeNull();
});

it('requires the collection and both JSON/PNG pins for an optional authored index', () => {
  const sha = 'c'.repeat(64), pin = 'd'.repeat(64), index = 'e'.repeat(64);
  const image = (row: StudioOpener) => ({ name: row.image.name, sha: row.image.sha256 });
  const command = buildFigureCollectionPowerShell('book.txt', sha, pin, [image(first), image(second)], 'atlasfolio', index)!;
  expect(command).toContain("--inline-figure './chapter-openers.json' --figure-index './figure-index.json' --style atlasfolio");
  for (const digest of [sha,pin,index,first.image.sha256,second.image.sha256]) expect(command).toContain(digest);
  expect(buildFigureCollectionPowerShell('book.txt', sha, pin, [image(first)], 'literary', index)).toBeNull();
  expect(buildFigureCollectionPowerShell('book.txt', sha, pin, [image(first)], 'literary')).not.toContain('--figure-index');
});

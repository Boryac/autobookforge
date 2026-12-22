import { afterEach, expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio does not depend on it.
import { createHash } from 'node:crypto';
import type { BookAst } from '../types';
import { stackPreviewCommand, verifyChapterArtStack, type StackFile, type StackInputs } from './studioChapterArtStack';

const bytes = (value: string) => new TextEncoder().encode(value).buffer;
const digest = (value: ArrayBuffer) => createHash('sha256').update(new Uint8Array(value)).digest();
const sha = (value: ArrayBuffer) => digest(value).toString('hex');
const file = (name: string, data: ArrayBuffer): StackFile => ({ name, size: data.byteLength, arrayBuffer: async () => data });
const json = (name: string, data: unknown) => file(name, bytes(JSON.stringify(data)));
const titles = ['第一章 观测', '第二章 书信'];
const paragraphs = [['山外札记', '这是一条旁注。'], ['初一', '见信好。', '沿岸复查。', '观察者']];
const ast: BookAst = { title: 'Demo', word_count: 0, total_blocks: 8, source_kind: 'txt',
  chapters: titles.map((title, index) => ({ id: String(index), title, word_count: 0, blocks: [
    { kind: 'heading', text: title }, ...paragraphs[index].map(text => ({ kind: 'paragraph' as const, text })),
  ] })) };
const blue = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9Y9ZjaUAAAAASUVORK5CYII='), c => c.charCodeAt(0)).buffer;
const gold = blue.slice(0); new Uint8Array(gold)[42] ^= 1; // distinction for static structural checking; not a decode assertion
const figure = { chapter_index: 0, chapter_title: titles[0], placement: 'chapter_opener', png: 'plate.png',
  sha256: sha(blue), alt: '观察图', caption: '图注' };
const watermark = { chapter_index: 0, chapter_title: titles[0], png: 'texture.png',
  sha256: sha(gold), credit: '底纹署名' };

function fixture(): StackInputs {
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, data: ArrayBuffer) => Uint8Array.from(digest(data)).buffer } });
  return {
    source: file("author's notes.txt", bytes(ast.chapters.flatMap(c => c.blocks.map(block => block.text)).join('\r\n'))),
    parent: json('design.json', { schema: 'autobookforge.authored-composition.v1', placements: [
      { kind: 'sidenote', chapter_title: titles[0], selection: 'note.json' },
      { kind: 'letter', chapter_title: titles[1], selection: 'letter.json' },
    ] }),
    children: [json('note.json', { chapter_index: 0, paragraph: paragraphs[0][0], note: paragraphs[0][1] }),
      json('letter.json', { chapter_index: 1, date: paragraphs[1][0], salutation: paragraphs[1][1],
        paragraphs: [paragraphs[1][2]], signoff: paragraphs[1][3] })],
    openers: json('chapter-openers.json', figure), watermarks: json('watermarks.json', watermark),
    images: [file('plate.png', blue), file('texture.png', gold)],
  };
}
afterEach(() => vi.unstubAllGlobals());

it('binds all exact checked source/manifest/image digests, and safely builds the explicit native command', async () => {
  const input = fixture();
  const proof = await verifyChapterArtStack(ast, input, () => true);
  expect(proof?.overlap.map(x => [x.index, x.title, x.opener.name, x.watermark.name])).toEqual([
    [0, titles[0], 'plate.png', 'texture.png'],
  ]);
  expect(proof?.adjacent).toHaveLength(8);
  const command = stackPreviewCommand(proof!);
  expect(command).toContain("'./author''s notes.txt'");
  expect(command).toContain("--chapter-watermark './watermarks.json' --inline-figure './chapter-openers.json' --stack-chapter-art");
  expect(command.match(/Get-FileHash/g)).toHaveLength(8);
  expect(command.indexOf(sha(blue))).toBeLessThan(command.indexOf('New-Item'));
});

it('refuses non-overlap, same bytes in two roles, modified pixels, altered text, extra or duplicated files and stale work', async () => {
  const input = fixture(), current = () => true;
  expect(await verifyChapterArtStack(ast, { ...input, watermarks: json('watermarks.json', {
    ...watermark, chapter_index: 1, chapter_title: titles[1],
  }) }, current)).toBeNull();
  expect(await verifyChapterArtStack(ast, { ...input, watermarks: json('watermarks.json', {
    ...watermark, sha256: sha(blue),
  }), images: [file('plate.png', blue), file('texture.png', blue)] }, current)).toBeNull();
  expect(await verifyChapterArtStack(ast, { ...input, images: [file('plate.png', gold), input.images[1]] }, current)).toBeNull();
  expect(await verifyChapterArtStack(ast, { ...input, source: file('changed.txt', bytes('异稿')) }, current)).toBeNull();
  expect(await verifyChapterArtStack(ast, { ...input, images: [input.images[0], input.images[0]] }, current)).toBeNull();
  expect(await verifyChapterArtStack(ast, { ...input, openers: file('chapter-openers.json', bytes(
    JSON.stringify(figure).replace('"chapter_index":', '"chapter_index":1,"chapter_index":'))) }, current)).toBeNull();
  expect(await verifyChapterArtStack(ast, input, () => false)).toBeNull();
});

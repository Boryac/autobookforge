import type { BookAst } from './types';

export const BUILTIN_SAMPLE = {
  source: { sampleId: 'river-notebook' },
  label: '渡口札记（内置示例）',
} as const;


export const SAMPLE_PRACTICE_FILENAME = '渡口札记.txt';

export async function readBuiltinSample(source: { sampleId: string }): Promise<BookAst> {
  if (source.sampleId !== BUILTIN_SAMPLE.source.sampleId) throw new Error('未知的内置示例稿件');
  const { default: sample } = await import('../src-tauri/samples/river-notebook.json');
  return structuredClone(sample as BookAst);
}

export async function readSamplePracticeTxt() {
  const book = await readBuiltinSample(BUILTIN_SAMPLE.source);
  // This pack is deliberately a two-chapter, plain-text specimen. Keep the input and the packaged demo authored body identical.
  const markers = ['第一章', '第二章'];
  if (book.chapters.length !== markers.length || book.chapters.some(chapter =>
    !chapter.title.trim() || /[\r\n]/.test(chapter.title) || !chapter.blocks.length ||
    chapter.blocks.some(block => block.kind !== 'paragraph' || !block.text.trim() || /[\r\n]/.test(block.text)))) {
    throw new Error('内置示例不是可直接导出的两章纯文本');
  }
  return '\ufeff' + book.chapters.map((chapter, index) => [markers[index] + ' ' + chapter.title, ...chapter.blocks.map(block => block.text)].join('\r\n\r\n'))
    .join('\r\n\r\n') + '\r\n';
}

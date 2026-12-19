import { describe, expect, it } from 'vitest';
import { computePreflight } from './preflight';
import type { BookAst, BuildOptions } from '../types';

const opts: BuildOptions = {
  preset: 'simple',
  category: 'novel',
  formats: ['epub'],
  base_font_size: null,
  vertical: false,
  enable_ruby: true,
  enable_bilingual: false,
  palette: 0,
  art_direction: null,
  cost_tier: 'L1',
  commercial: false,
  allow_noncommercial: false,
  emit_artwork: true,
  out_dir: 'output',
};

function book(partial: Partial<BookAst>): BookAst {
  return {
    title: '测试书',
    author: '作者',
    language: 'zh-CN',
    chapters: [
      {
        id: 'c1',
        title: '第一章',
        blocks: [{ kind: 'paragraph', text: '这是正常的一段文字。' }],
        word_count: 10,
      },
    ],
    total_blocks: 1,
    word_count: 10,
    source_kind: 'txt',
    ...partial,
  };
}

describe('computePreflight', () => {
  it('空书稿不可发布（含阻断项）', () => {
    const r = computePreflight(book({ title: '', chapters: [] }), opts);
    expect(r.ready).toBe(false);
    expect(r.summary.errors).toBeGreaterThanOrEqual(2);
  });

  it('正常书稿可发布', () => {
    const r = computePreflight(book({}), opts);
    expect(r.ready).toBe(true);
    expect(r.summary.errors).toBe(0);
  });

  it('检测替换字符（编码错误）', () => {
    const r = computePreflight(
      book({ chapters: [{ id: 'c1', title: '一', blocks: [{ kind: 'paragraph', text: '乱码��' }], word_count: 4 }] }),
      opts,
    );
    expect(r.checks.find((c) => c.id === 'encoding.replacement')?.severity).toBe('error');
    expect(r.ready).toBe(false);
  });

  it('检测中文后半角标点', () => {
    const r = computePreflight(
      book({ chapters: [{ id: 'c1', title: '一', blocks: [{ kind: 'paragraph', text: '你好,世界.' }], word_count: 6 }] }),
      opts,
    );
    expect(r.checks.find((c) => c.id === 'typography.halfwidth_punct')?.severity).toBe('info');
  });

  it('空章节告警', () => {
    const r = computePreflight(
      book({ chapters: [{ id: 'c1', title: '空章', blocks: [], word_count: 0 }] }),
      opts,
    );
    expect(r.summary.warns).toBeGreaterThanOrEqual(1);
  });
});

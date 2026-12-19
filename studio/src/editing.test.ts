import { describe, expect, it } from 'vitest';
import { mockApplyPatches, mockAutoFix, mockProofread, mockSearchReplace } from './core/editing';
import { sampleBook } from './mock';
import { DEFAULT_OPTIONS } from './state/store';
import type { BookAst, PatchApplyInput } from './types';

function astWith(text: string): BookAst {
  const base = sampleBook();
  base.chapters = [
    {
      id: 'c0',
      title: '第一章',
      blocks: [{ kind: 'paragraph', text }],
      word_count: text.length,
    },
  ];
  base.total_blocks = 1;
  base.word_count = text.length;
  return base;
}

describe('editing 前端副本（mock 与 Rust 同语义）', () => {
  it('精校检出成语错字与半角标点，映射块坐标', () => {
    const dto = mockProofread(astWith('他迫不急待地跑了,很快。'), {
      levels: 'L1,L2',
      terms: [],
      protect: [],
      enable_l4: false,
    });
    const idiom = dto.patches.find((p) => p.original === '迫不急待');
    expect(idiom).toBeDefined();
    expect(idiom!.replacement).toBe('迫不及待');
    expect(idiom!.chapter_index).toBe(0);
    const punct = dto.patches.filter((p) => p.original === ',');
    expect(punct.length).toBeGreaterThan(0);
  });

  it('采纳补丁写回 AST（偏移失效时回退查找）', () => {
    const ast = astWith('他迫不急待地跑了。');
    const dto = mockProofread(ast, { levels: 'L1,L2', terms: [], protect: [], enable_l4: false });
    const inputs: PatchApplyInput[] = dto.patches.map((p) => ({
      chapter_index: p.chapter_index,
      block_index: p.block_index,
      block_start: p.block_start,
      original: p.original,
      replacement: p.replacement,
    }));
    const res = mockApplyPatches(ast, inputs);
    expect(res.applied).toBeGreaterThanOrEqual(1);
    expect(res.ast.chapters[0].blocks[0].text).toContain('迫不及待');
    expect(res.ast.chapters[0].blocks[0].text).not.toContain('迫不急待');
  });

  it('自动修复半角标点并复检', () => {
    const res = mockAutoFix(astWith('中文,半角!标点'), DEFAULT_OPTIONS);
    expect(res.applied).toBe(2);
    expect(res.ast.chapters[0].blocks[0].text).toBe('中文，半角！标点');
    expect(res.report.summary.errors).toBe(0);
  });

  it('检索预览与批量替换', () => {
    const ast = astWith('山雨欲来,风满楼。远处,云海翻涌。');
    const req = {
      query: ',',
      regex: false,
      case_insensitive: false,
      scope_chapter: null,
      replacement: '，',
      replace: false,
    };
    const rep = mockSearchReplace(ast, req);
    expect(rep.matches.length).toBe(2);
    expect(rep.ast).toBeUndefined();

    const rep2 = mockSearchReplace(ast, { ...req, replace: true });
    expect(rep2.replaced_blocks).toBe(1);
    expect(rep2.ast!.chapters[0].blocks[0].text).toBe('山雨欲来，风满楼。远处，云海翻涌。');
  });

  it('正则替换支持捕获组语义的命中范围', () => {
    const ast = astWith('山雨欲来,风满楼。');
    const rep = mockSearchReplace(ast, {
      query: '(欲来),(风)',
      regex: true,
      case_insensitive: false,
      scope_chapter: null,
      replacement: '欲来，风',
      replace: true,
    });
    expect(rep.matches.length).toBe(1);
    expect(rep.ast!.chapters[0].blocks[0].text).toBe('山雨欲来，风满楼。');
  });

  it('范围限定章节生效', () => {
    const base = sampleBook();
    const rep = mockSearchReplace(base, {
      query: '山',
      regex: false,
      case_insensitive: false,
      scope_chapter: 0,
      replacement: '山',
      replace: false,
    });
    expect(rep.matches.every((m) => m.chapter_index === 0)).toBe(true);
    expect(rep.matches.length).toBeGreaterThan(0);
  });
});

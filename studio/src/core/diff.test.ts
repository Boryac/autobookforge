import { describe, expect, it } from 'vitest';
import { diffText, diffStats } from './diff';

describe('diffText（字符级 LCS）', () => {
  it('插入单字', () => {
    const parts = diffText('今天气很好。', '今天天气很好。');
    expect(parts.some((p) => p.op === 'insert' && p.text.includes('天'))).toBe(true);
    expect(parts.some((p) => p.op === 'equal')).toBe(true);
    expect(diffStats(parts).insert).toBe(1);
  });

  it('完全相同 -> 全 equal', () => {
    const parts = diffText('完全一致', '完全一致');
    expect(parts.every((p) => p.op === 'equal')).toBe(true);
    expect(diffStats(parts)).toEqual({ insert: 0, delete: 0 });
  });

  it('删除', () => {
    const parts = diffText('这是多余的句子。', '这是句子。');
    expect(diffStats(parts).delete).toBeGreaterThan(0);
  });

  it('相邻同类片段被合并', () => {
    const parts = diffText('abcXYZdef', 'abcdef');
    const del = parts.filter((p) => p.op === 'delete');
    expect(del.length).toBe(1);
    expect(del[0].text).toBe('XYZ');
  });
});

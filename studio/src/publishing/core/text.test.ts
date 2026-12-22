import { describe, expect, it } from 'vitest';
import { byteLength, byteOffset, charIndex } from './text';

describe('text 坐标换算（与引擎 UTF-8 字节偏移契约一致）', () => {
  it('纯 ASCII：字节偏移与 UTF-16 下标相同', () => {
    expect(byteOffset('abcde', 3)).toBe(3);
    expect(charIndex('abcde', 3)).toBe(3);
  });

  it('CJK 混排：按 UTF-8 字节换算到码点边界', () => {
    const s = '山雨欲来,风满楼。';
    const comma = s.indexOf(','); // 4 个汉字之后
    const bytes = byteOffset(s, comma);
    expect(bytes).toBe(12);
    expect(charIndex(s, bytes)).toBe(comma);
    expect(s.slice(charIndex(s, bytes))).toBe(',风满楼。');
  });

  it('越过文本末尾时钳制', () => {
    expect(charIndex('中文', 999)).toBe(2);
    expect(byteLength('中文')).toBe(6);
  });

  it('增补平面字符（4 字节 / 2 码元）不越界', () => {
    const s = '甲𠀋乙';
    const idx = s.indexOf('乙');
    expect(charIndex(s, byteOffset(s, idx))).toBe(idx);
  });
});

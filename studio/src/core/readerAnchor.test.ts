import { describe, expect, it } from 'vitest';
import { anchorAt, offsetAt } from './readerAnchor';

describe('reader preview synchronized paragraph anchors', () => {
  it('keeps the same reading position across unequal wrapping and font sizes', () => {
    const source = [{ start: 0, end: 60 }, { start: 60, end: 160 }, { start: 160, end: 200 }];
    const target = [{ start: 20, end: 140 }, { start: 140, end: 440 }, { start: 440, end: 540 }];
    const anchor = anchorAt(source, 85);
    expect(anchor).toEqual({ block: 1, progress: 0.25 });
    expect(offsetAt(target, anchor!)).toBe(215);
  });
  it('clamps outside measured content and handles an empty chapter', () => {
    expect(anchorAt([], 10)).toBeUndefined();
    expect(anchorAt([{ start: 10, end: 30 }], -20)).toEqual({ block: 0, progress: 0 });
    expect(anchorAt([{ start: 10, end: 30 }], 600)).toEqual({ block: 0, progress: 1 });
    expect(offsetAt([], { block: 0, progress: 0.5 })).toBeUndefined();
  });
});

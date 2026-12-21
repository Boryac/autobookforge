import { describe, expect, it } from 'vitest';
import { browserPrintProof, printSpec } from './printProof';

describe('facing-page print proof', () => {
  it('preserves the opening and closing blank instead of inventing page numbers', () => {
    const spec = printSpec('a5', 4);
    const first = browserPrintProof(spec, 0);
    expect([first.left.number, first.right.number]).toEqual([null, 1]);
    const middle = browserPrintProof(spec, 1);
    expect([middle.left.number, middle.right.number]).toEqual([2, 3]);
    expect(middle.left.content.x - middle.left.trim.x).toBe(12);
    expect(middle.right.content.x - middle.right.trim.x).toBe(18);
    const last = browserPrintProof(spec, 2);
    expect([last.left.number, last.right.number]).toEqual([4, null]);
    expect(last.estimated_spine_mm).toBeCloseTo(0.2);
  });
  it('carries exact trim and bleed measurements and rejects out-of-range spreads', () => {
    const spec = printSpec('trade', 3);
    const proof = browserPrintProof(spec, 1);
    expect(proof.bleed.width).toBeCloseTo(310.8);
    expect(proof.left.trim.height).toBe(228.6);
    expect(() => browserPrintProof(spec, 2)).toThrow();
  });
});

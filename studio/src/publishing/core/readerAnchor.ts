export interface BlockRange { start: number; end: number }
export interface ReaderAnchor { block: number; progress: number }
const clamp = (value: number) => Math.max(0, Math.min(1, value));

export function anchorAt(ranges: BlockRange[], offset: number): ReaderAnchor | undefined {
  if (!ranges.length) return undefined;
  let low = 0;
  let high = ranges.length - 1;
  while (low < high) {
    const middle = Math.ceil((low + high) / 2);
    if (ranges[middle].start <= offset) low = middle;
    else high = middle - 1;
  }
  const { start, end } = ranges[low];
  return { block: low, progress: end > start ? clamp((offset - start) / (end - start)) : 0 };
}

export function offsetAt(ranges: BlockRange[], anchor: ReaderAnchor): number | undefined {
  const range = ranges[anchor.block];
  return range && range.start + (range.end - range.start) * clamp(anchor.progress);
}

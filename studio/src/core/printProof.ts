const TRIMS = { a5: [148, 210], b5: [176, 250], trade: [152.4, 228.6] } as const;
export type Trim = keyof typeof TRIMS;

export interface PrintSpec {
  trim_width_mm: number;
  trim_height_mm: number;
  bleed_mm: number;
  inner_margin_mm: number;
  outer_margin_mm: number;
  top_margin_mm: number;
  bottom_margin_mm: number;
  paper_caliper_mm: number;
  page_count: number;
}

export interface RectMm {
  x: number; y: number; width: number; height: number;
}

interface ProofPage {
  number: number | null;
  trim: RectMm;
  content: RectMm;
}

export interface PrintSpread {
  bleed: RectMm;
  left: ProofPage;
  right: ProofPage;
  fold_x_mm: number;
  estimated_spine_mm: number;
}

export function printSpec(trim: Trim, pageCount: number): PrintSpec {
  const [trim_width_mm, trim_height_mm] = TRIMS[trim];
  return { trim_width_mm, trim_height_mm, bleed_mm: 3, inner_margin_mm: 18, outer_margin_mm: 12, top_margin_mm: 10, bottom_margin_mm: 16, paper_caliper_mm: 0.1, page_count: pageCount };
}

/** Browser demonstrations use the same recto-first pagination contract without native IPC. */
export function browserPrintProof(spec: PrintSpec, index: number): PrintSpread {
  const { trim_width_mm: width, trim_height_mm: height, bleed_mm: b, inner_margin_mm: inner, outer_margin_mm: outer, top_margin_mm: top, bottom_margin_mm: bottom, paper_caliper_mm: paper, page_count: count } = spec;
  if (!Number.isSafeInteger(count) || count < 1 || !Number.isSafeInteger(index) || index < 0 || index > Math.floor(count / 2)) throw new Error('Invalid print spread');
  const contentWidth = width - inner - outer;
  const contentHeight = height - top - bottom;
  if ([width, height, b, inner, outer, top, bottom, paper].some(value => !Number.isFinite(value) || value < 0) || contentWidth <= 0 || contentHeight <= 0 || paper <= 0) throw new Error('Invalid print dimensions');
  const even = index * 2;
  const odd = even + 1;
  const page = (x: number, leading: number, number: number | null): ProofPage => ({
    number, trim: { x, y: b, width, height },
    content: { x: x + leading, y: b + top, width: contentWidth, height: contentHeight },
  });
  const fold = b + width;
  return {
    bleed: { x: 0, y: 0, width: 2 * width + 2 * b, height: height + 2 * b },
    left: page(b, outer, even || null), right: page(fold, inner, odd <= count ? odd : null),
    fold_x_mm: fold, estimated_spine_mm: Math.ceil(count / 2) * paper,
  };
}

// IPC 契约类型 —— 与 crates/abf-studio-core 的 DTO 一一对应（serde 字段为 snake_case）。

export type BlockKindName = 'heading' | 'paragraph' | 'quote' | 'separator';

export interface BlockDto {
  kind: BlockKindName;
  level?: number;
  text: string;
}

export interface ChapterDto {
  id: string;
  title: string;
  blocks: BlockDto[];
  word_count: number;
}

export interface BookAst {
  title: string;
  author?: string;
  language?: string;
  chapters: ChapterDto[];
  total_blocks: number;
  word_count: number;
  source_kind: string;
  source_encoding?: string;
  encoding_confidence?: number;
}

export interface BuildOptions {
  preset: string;
  formats: string[];
  base_font_size: number | null;
  vertical: boolean;
  enable_ruby: boolean;
  enable_bilingual: boolean;
  palette: number;
  art_direction: string | null;
  cost_tier: string;
  commercial: boolean;
  allow_noncommercial: boolean;
  emit_artwork: boolean;
  out_dir: string;
}

export interface BuildReportDto {
  book_title: string;
  chapters: number;
  blocks: number;
  cache_hit: boolean;
  changed_chapters: number;
  cover?: string;
  artworks: string[];
  cost_tier: string;
  estimated_cost_micros: number;
  epub?: string;
  pdf?: string;
  elapsed_ms: number;
}

export interface SlotPlanDto {
  slot: string;
  mode: string;
  est_cost_micros: number;
}

export interface MuseumItemDto {
  id: string;
  title: string;
  provider: string;
  license: string;
  tags: string[];
}

export interface AssetsReportDto {
  tier: string;
  notes: string;
  total_cost_micros: number;
  plans: SlotPlanDto[];
  allowed: number;
  isolated: number;
  isolated_ids: string[];
  museum: MuseumItemDto[];
  curated_count: number;
}

export interface StyleSheetDto {
  name: string;
  background: string;
  foreground: string;
  accent: string;
  display_family: string;
  body_family: string;
  motif: string;
  line_weight: number;
  density: number;
}

export interface VisualPreviewDto {
  sheet: StyleSheetDto;
  cover_svg: string;
  volume_opening_svg: string;
  chapter_banner_svg: string;
}

export type Severity = 'ok' | 'info' | 'warn' | 'error';

export interface CheckDto {
  id: string;
  label: string;
  severity: Severity;
  detail: string;
  fix?: string;
}

export interface PreflightSummary {
  errors: number;
  warns: number;
  ok: number;
}

export interface PreflightReport {
  checks: CheckDto[];
  summary: PreflightSummary;
  ready: boolean;
}

export type DiffOp = 'equal' | 'insert' | 'delete';

export interface DiffPart {
  op: DiffOp;
  text: string;
}

export type StudioMode = 'quick' | 'studio';

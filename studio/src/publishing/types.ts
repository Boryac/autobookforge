// IPC 契约类型 —— 与 crates/abf-studio-core 的 DTO 一一对应（serde 字段为 snake_case）。

export type BlockKindName =
  | 'heading'
  | 'paragraph'
  | 'quote'
  | 'separator'
  | 'verse'
  | 'dialogue'
  | 'stage_direction'
  | 'exercise'
  | 'knowledge'
  | 'sidebar';

export interface BlockDto {
  kind: BlockKindName;
  level?: number;
  text: string;
  translation?: string;
}

export interface ChapterDto {
  id: string;
  title: string;
  blocks: BlockDto[];
  word_count: number;
}

export interface StudioVolume { id: string; name: string; chapter_ids: string[] }

export interface BookAst {
  /** Studio-only grouping; chapter sequence and export are independent. */
  studio_volumes?: StudioVolume[];
  title: string;
  author?: string;
  language?: string;
  chapters: ChapterDto[];
  total_blocks: number;
  word_count: number;
  source_kind: string;
  source_encoding?: string;
  encoding_confidence?: number;
  // ==== 扩展元数据（EPUB OPF / 版权页的单一数据源）====
  /** 内容简介（`dc:description`，兼作封底文案）。 */
  description?: string;
  subtitle?: string;
  publisher?: string;
  isbn?: string;
  publish_date?: string;
  rights?: string;
  subject?: string;
  series_name?: string;
  series_index?: string;
}

export interface BuildOptions {
  epub_volume_toc?: boolean;
  pdf_book_endnotes?: boolean;
  local_quality?: boolean;
  preset: string;
  /** 内容品类：叠加品类模板包（novel / textbook / poetry / academic / children）。 */
  category: string;
  /** 精排模板 id（40 套内置模板之一）；null 时使用品类默认模板包。 */
  template?: string | null;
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
  colophon?: boolean;
  /** 是否生成扉页；缺省沿用品类模板的默认值。 */
  title_page?: boolean | null;
  /** 发行渠道预设：kdp / apple-books / wechat-read / jd-read / dangdang / publisher；null 为通用。 */
  channel?: string | null;
  /** 试读样章：仅导出前 N 章并追加试读尾页；null 为完整导出。 */
  sample_chapters?: number | null;
  /** Null/absent means full export unless legacy chapters are set. An invalid active trial remains explicit. */
  studio_sample?: StudioSampleOptions | null;
}

export interface StudioSampleOptions {
  mode: 'chapters' | 'percent';
  amount: string;
  purchase_url?: string | null;
  public_synopsis?: string | null;
}

/** 无障碍合规报告（EAA / WCAG 2.1）。 */
export interface A11yCheck {
  id: string;
  label: string;
  status: 'pass' | 'warn' | 'fail';
  detail: string;
}

export interface ContrastPair {
  label: string;
  fg: string;
  bg: string;
  ratio: number;
  level: string;
}

export interface A11yReport {
  standard: string;
  checks: A11yCheck[];
  contrast: ContrastPair[];
  passed: number;
  warnings: number;
  failures: number;
  compliant: boolean;
}

export interface A11yReportDto {
  report: A11yReport;
  markdown: string;
}

/** 书稿体检 BI 报告（abf-bi）。 */
export interface ChapterBi {
  index: number;
  title: string;
  chars: number;
  paragraphs: number;
  dialogue_ratio: number;
  avg_sentence_len: number;
  readability: number;
  headings: number;
}

export interface RepeatedSegment {
  text: string;
  count: number;
  chapters: number[];
}

export interface BiSuggestion {
  kind: string;
  chapter_index?: number | null;
  message: string;
}

export interface BookBiReport {
  title: string;
  chapters: ChapterBi[];
  total_chars: number;
  total_paragraphs: number;
  dialogue_ratio: number;
  readability: number;
  rhythm: string;
  repeated_paragraphs: RepeatedSegment[];
  suggestions: BiSuggestion[];
}

/** 结构编辑操作（对应 studio_core::StructureOp，serde tag = kind）。 */
export interface ChapterRenameEntry { chapter_id: string; expected_title: string; title: string }

export type StructureOp =
  | { kind: 'move'; from: number; to: number }
  | { kind: 'reorder'; chapter_ids: string[] }
  | { kind: 'merge'; index: number }
  | { kind: 'split'; index: number; at_block: number }
  | { kind: 'rename'; index: number; title: string }
  | { kind: 'rename_batch'; entries: ChapterRenameEntry[] };

/** 品类 / 精排模板目录项（template_catalog / category_catalog）。 */
export interface TemplateInfo {
  id: string;
  /** 模板家族 id（classic / academic / genre / practical）；品类目录为空串。 */
  family: string;
  /** 所属品类 id。 */
  category: string;
  /** 名称（中文, English）。 */
  name: [string, string];
  /** 版式说明（中文, English）。 */
  blurb: [string, string];
  font_scale: number;
  title_page: boolean;
  vertical: boolean;
}

export interface BuildReportDto {
  /** Ephemeral capability from a fresh verified native trial only. */
  trial_copy_id?: number;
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
  output_dir?: string;
  local_quality?: LocalQualityReport;
}

export interface LocalQualityReport {
  workflow_version: string;
  bounded_skips: number;
  normalization_count: number;
  review?: LocalReviewReport;
  preflight_warning_count: number;
  designed_chapters: number;
  epub_editorial: boolean;
  pdf_standard_layout: boolean;
  audit_path?: string | null;
}

export interface LocalReviewReport {
  total: number;
  scanned_blocks: number;
  non_paragraph: number;
  source_protection: number;
  structured_or_ambiguous: number;
  budget: number;
  coverage_limited: boolean;
  items_truncated: boolean;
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

export interface FontFamilyDto {
  number: number;
  id: string;
  family: string;
  chinese_name?: string | null;
  group: string;
  plan: string;
  state: string;
  license?: string | null;
}

export interface OfficialAssetSourceDto {
  id: string;
  name: string;
  group: string;
  url: string;
  license: string;
  commercial_ok: boolean;
  delivery: string;
  description: string;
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
  fonts?: FontFamilyDto[];
  official_sources?: OfficialAssetSourceDto[];
  library_count?: number;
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
  pdf_typst_on_path?: boolean;
  checks: CheckDto[];
  summary: PreflightSummary;
  ready: boolean;
}

export type DiffOp = 'equal' | 'insert' | 'delete';

export interface DiffPart {
  op: DiffOp;
  text: string;
}

// ==== M3.5 编辑服务 ====

export type ProofLevelName = 'L1' | 'L2' | 'L3' | 'L4';

export interface ProofreadOptions {
  levels: string;
  terms: string[];
  protect: string[];
  enable_l4: boolean;
}

export interface ProofPatchDto {
  id: number;
  chapter_index: number;
  block_index: number;
  block_start: number;
  original: string;
  replacement?: string;
  kind: 'review' | 'strip';
  level: ProofLevelName;
  reason: string;
  confidence: number;
  actionable: boolean;
}

export interface ProofreadDto {
  patches: ProofPatchDto[];
  total: number;
  scanned_bytes: number;
  protected_bytes: number;
}

export interface PatchApplyInput {
  chapter_index: number;
  block_index: number;
  block_start: number;
  original: string;
  replacement?: string;
}

export interface ApplyPatchesResult {
  ast: BookAst;
  applied: number;
  skipped: number;
  details: string[];
}

export interface AutoFixResult {
  ast: BookAst;
  applied: number;
  skipped: number;
  details: string[];
  report: PreflightReport;
}

export interface SearchRequest {
  query: string;
  regex: boolean;
  case_insensitive: boolean;
  scope_chapter?: number | null;
  scope_chapter_ids?: string[];
  replacement: string;
  replace: boolean;
}

export interface SearchMatch {
  chapter_index: number;
  block_index: number;
  start: number;
  end: number;
  before: string;
  text: string;
  after: string;
  block_kind: string;
}

export interface SearchReport {
  replacement_hold?: 'match_limit' | 'zero_width_match';
  error?: string;
  matches: SearchMatch[];
  total: number;
  truncated: boolean;
  ast?: BookAst;
  replaced_blocks: number;
}

export type StudioMode = 'quick' | 'studio';

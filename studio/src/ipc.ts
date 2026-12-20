// IPC 桥接：Tauri 运行时走 @tauri-apps/api invoke，否则回退 mock.ts，保证浏览器可跑。
import type {
  A11yReportDto,
  ApplyPatchesResult,
  AssetsReportDto,
  AutoFixResult,
  BlockDto,
  BookAst,
  BookBiReport,
  BuildOptions,
  BuildReportDto,
  DiffPart,
  PatchApplyInput,
  PreflightReport,
  ProofreadDto,
  ProofreadOptions,
  SearchReport,
  SearchRequest,
  StructureOp,
  TemplateInfo,
  VisualPreviewDto,
} from './types';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const { mockInvoke } = await import('./mock');
  return mockInvoke<T>(cmd, args);
}

export const api = {
  /** 摄取文件为可编辑 AST。 */
  ingestBook: (path: string) => call<BookAst>('ingest_book', { path }),

  /** 导入随 Studio 内嵌的示例书稿。 */
  ingestSample: (id: string) => call<BookAst>('ingest_sample', { id }),

  /** 内置精排模板目录（40 套，按家族顺序）。 */
  templateCatalog: () => call<TemplateInfo[]>('template_catalog'),

  /** 内置品类默认模板包目录（5 个品类）。 */
  categoryCatalog: () => call<TemplateInfo[]>('category_catalog'),

  /** Quick Mode：直接由文件构建。 */
  buildFromInput: (input: string, options: BuildOptions) => call<BuildReportDto>('build_from_input', { input, options }),

  /** Studio Mode：由编辑后的 AST 重新构建。 */
  buildFromAst: (ast: BookAst, options: BuildOptions) => call<BuildReportDto>('build_from_ast', { ast, options }),

  /** 三级视觉成本路由 + 许可红线。 */
  planAssets: (tier: string, chapters: number, commercial: boolean) =>
    call<AssetsReportDto>('plan_assets', { tier, chapters, commercial }),

  /** 封面 / 卷首 / 章头 SVG。 */
  visualPreview: (title: string, genre: string | null, palette: number) =>
    call<VisualPreviewDto>('visual_preview', { title, genre, palette }),

  /** 出版前体检。 */
  preflight: (ast: BookAst, options: BuildOptions) => call<PreflightReport>('preflight', { ast, options }),

  /** 字符级 diff。 */
  diffText: (original: string, revised: string) => call<DiffPart[]>('diff_text', { original, revised }),

  /** 与导出同源的 Reflowable HTML（预览 iframe 用）。 */
  renderPreviewHtml: (ast: BookAst, options: BuildOptions) =>
    call<string>('render_preview_html', { ast, options }),

  /** 精校：产出映射到块坐标的结构化补丁。 */
  proofreadText: (ast: BookAst, options: ProofreadOptions) =>
    call<ProofreadDto>('proofread_text', { ast, options }),

  /** 审校台：把采纳的补丁写回 AST。 */
  applyProofPatches: (ast: BookAst, patches: PatchApplyInput[]) =>
    call<ApplyPatchesResult>('apply_proof_patches', { ast, patches }),

  /** 体检低风险项一键自动修复 + 复检。 */
  preflightAutoFix: (ast: BookAst, options: BuildOptions) =>
    call<AutoFixResult>('preflight_auto_fix', { ast, options }),

  /** 全文检索替换（replace=false 仅预览命中）。 */
  searchReplace: (ast: BookAst, request: SearchRequest) =>
    call<SearchReport>('search_replace', { ast, request }),

  /** 无障碍合规报告（EAA / WCAG 2.1）：结构化结果 + 归档 Markdown。 */
  a11yReport: (ast: BookAst, options: BuildOptions) =>
    call<A11yReportDto>('a11y_report', { ast, options }),

  /** 审阅交付包（自包含 HTML，含精校批注对比）。 */
  exportReviewPackage: (ast: BookAst, options: ProofreadOptions) =>
    call<string>('export_review_package', { ast, options }),

  /** 书稿体检 BI 报告（确定性统计 + 结构建议）。 */
  bookBi: (ast: BookAst) => call<BookBiReport>('book_bi', { ast }),

  /** 结构编辑：章节重排 / 合并 / 拆分 / 重命名（返回新 AST）。 */
  structureEdit: (ast: BookAst, op: StructureOp) => call<BookAst>('structure_edit', { ast, op }),
};

export type { BlockDto };

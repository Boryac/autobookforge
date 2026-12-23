// IPC 桥接：Tauri 运行时走 @tauri-apps/api invoke，否则回退 mock.ts，保证浏览器可跑。
import type {
  A11yReportDto,
  ApplyPatchesResult,
  AssetsReportDto,
  AutoFixResult,
  BlockDto,
  BookAst,
  BookBiReport,
  ChapterDto,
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

import type { EpubIntake } from './core/epubArtwork';
import type { AtxNoteIntake, ImportNoteRelinkChoice, ImportNoteRelinkConfirmation, ImportNoteRelinkPreview } from './core/importNoteReview';
import type { PrintSpec, PrintSpread } from './core/printProof';
import type { PlaygroundRequest, PlaygroundReport } from './core/skillsPlayground';
import type { ExportHistoryEntry, RecoveryPreview, RecoveryResult, RegisteredEditionLineage, RetainedEpubAudit } from './core/exportHistory';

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

import type { SemanticDiffReport } from './core/semanticDiff';

import type { StoredDraftStyle, StudioDraft } from './core/studioDraft';

import type { CompatibilityMatrix } from './core/readerCompatibility';

import type { QualityDossier, QualityReviewInput } from './core/qualityDossier';

import type { StarterForm, StarterPreview, StarterReceipt } from './core/workspaceStarter';

export interface ShelfCatalog { books: { id: string; bookfile: string; series: string | null }[]; series: { id: string; name: string }[] }
export interface ShelfDetails { title: string; author: string | null; language: string | null; publisher: string | null; rights: string | null; series_name: string | null; template: string | null; base_font_size: number; vertical: boolean; chapter_files: number }
export interface ShelfProofReceipt { member_id: string; epub: string; receipt_blake3: string; verification_id: number; previous_verification_id: number | null; publication_approved: false }
export interface ShelfProofComparison {
  member_id: string;
  earlier: { chapters: number; blocks: number; epub_bytes: number };
  later: { chapters: number; blocks: number; epub_bytes: number };
  saved_inputs_changed: boolean;
  epub_bytes_changed: boolean;
  changed_source_fields: ('title' | 'author' | 'language' | 'publisher' | 'template')[];
  publication_approved: false;
}
export interface ShelfProofVerification {
  member_id: string;
  artifact_bytes: number;
  artifact_intact: true;
  saved_source: 'matches' | 'changed' | 'unavailable';
  publication_approved: false;
}
export interface ShelfSavedCheck {
  proof_confirmation_id: number | null;
  member_id: string;
  template: string | null;
  template_origin: 'builtin' | 'workspace' | 'series' | 'book';
  formats: { format: string; channel_compatible: boolean | null }[];
  channel: { id: string; issues: { field: string; severity: string }[] } | null;
  actions: { total: number; truncated: boolean; items: {
    code: string; severity: string; repair_hint: string;
    location: { chapter_ordinal: number; block_ordinal: number | null } | null;
  }[] };
  content: { ready: boolean; errors: Record<string, number>; warnings: Record<string, number>; infos: Record<string, number> };
  ready_for_export_review: boolean;
  renderers_run: false;
  publication_approved: false;
}
const deskShelf = <T>(cmd: string, args: Record<string, unknown>) =>
  isTauri() ? call<T>(cmd, args) : Promise.reject(new Error('Workspace shelves require desktop Studio.'));

import type { EditorialActionResult, EditorialApprovalRequest, EditorialPreview, EditorialPreviewRequest, EditorialRollbackRequest } from './core/editorialProposal';

import type { BookAst as ClassicBookAst } from '../types';
import type { WorkbenchApprovalRequest, WorkbenchPreview, WorkbenchPreviewRequest, WorkbenchRollbackRequest } from './core/workbenchEditorial';

function desktopEditorial<T>(command: string, request: EditorialPreviewRequest | EditorialApprovalRequest | EditorialRollbackRequest | WorkbenchPreviewRequest | WorkbenchApprovalRequest | WorkbenchRollbackRequest) {
  return isTauri() ? call<T>(command, { request }) : Promise.reject(new Error('Controlled editorial review requires desktop Studio.'));
}

export const api = {
  editorialPreview: (request: EditorialPreviewRequest) => desktopEditorial<EditorialPreview>('studio_editorial_preview', request),
  editorialApproveSelected: (request: EditorialApprovalRequest) => desktopEditorial<EditorialActionResult>('studio_editorial_approve_selected', request),
  editorialRollbackLast: (request: EditorialRollbackRequest) => desktopEditorial<EditorialActionResult>('studio_editorial_rollback_last', request),
  workbenchPreview: (request: WorkbenchPreviewRequest) => desktopEditorial<WorkbenchPreview>('studio_workbench_preview', request),
  workbenchApproveSelected: (request: WorkbenchApprovalRequest) => desktopEditorial<EditorialActionResult>('studio_workbench_approve_selected', request),
  workbenchPreviewStructure: (request: WorkbenchRollbackRequest) => desktopEditorial<ClassicBookAst>('studio_workbench_preview_structure', request),
  workbenchRollbackLast: (request: WorkbenchRollbackRequest) => desktopEditorial<EditorialActionResult>('studio_workbench_rollback_last', request),
  workspaceShelf: (path: string) => deskShelf<ShelfCatalog>('workspace_shelf', { path }),
  workspaceShelfDetails: (path: string, id: string) => deskShelf<ShelfDetails>('workspace_shelf_details', { path, id }),
  workspaceStarterPreview: (path: string, form: StarterForm) => deskShelf<StarterPreview>('workspace_starter_preview', { path, form }),
  workspaceStarterCancel: (confirmationId: number) => deskShelf<void>('workspace_starter_cancel', { confirmationId }),
  workspaceStarterCreate: (path: string, confirmationId: number) => deskShelf<StarterReceipt>('workspace_starter_create', { path, confirmationId }),
  workspaceStarterCancelOpen: (confirmationId: number) => deskShelf<void>('workspace_starter_cancel_open', { confirmationId }),
  workspaceStarterOpen: (path: string, confirmationId: number) => deskShelf<BookAst>('workspace_starter_open', { path, confirmationId }),
  workspaceShelfOpen: (path: string, id: string) => deskShelf<BookAst>('workspace_shelf_open', { path, id }),
  workspaceShelfPreflight: (path: string, id: string) =>
    deskShelf<ShelfSavedCheck>('workspace_shelf_preflight', { path, id }),
  workspaceShelfCancelProof: (confirmationId: number) => deskShelf<void>('workspace_shelf_cancel_proof', { confirmationId }),
  workspaceShelfBuildEpubProof: (path: string, id: string, confirmationId: number) =>
    deskShelf<ShelfProofReceipt>('workspace_shelf_build_epub_proof', { path, id, confirmationId }),
  workspaceShelfForgetProof: (verificationId: number) => deskShelf<void>('workspace_shelf_forget_proof', { verificationId }),
  workspaceShelfVerifyEpubProof: (path: string, id: string, verificationId: number) =>
    deskShelf<ShelfProofVerification>('workspace_shelf_verify_epub_proof', { path, id, verificationId }),
  workspaceShelfCompareEpubProofs: (path: string, id: string, earlierId: number, laterId: number) =>
    deskShelf<ShelfProofComparison>('workspace_shelf_compare_epub_proofs', { path, id, earlierId, laterId }),
  internalQualityReview: (input: QualityReviewInput) => isTauri()
    ? call<QualityDossier>('internal_quality_review', { inputJson: JSON.stringify(input) })
    : Promise.reject(new Error('Internal review requires desktop Studio. / 内部送审检查需要桌面版。')),
  readerCompatibility: (ast: BookAst, options: BuildOptions, fixtureJson: string | null) => isTauri()
    ? call<CompatibilityMatrix>('reader_compatibility', { ast, options, fixtureJson })
    : Promise.reject(new Error('Reader compatibility requires desktop Studio. / 读屏兼容分析需要桌面版。')),
  saveStudioDraft: (path: string, manuscript: BookAst, style: StoredDraftStyle) =>
    call<string>('save_studio_draft', { path, manuscript, style }),
  openStudioDraft: (path: string) => call<StudioDraft>('open_studio_draft', { path }),
  projectSemanticDiff: (before: BookAst, after: BookAst) => isTauri()
    ? call<SemanticDiffReport>('project_semantic_diff', { before, after })
    : Promise.reject(new Error('Semantic analysis requires desktop Studio. / 语义对比需要桌面版。')),
  renderColophon: (ast: BookAst, options: BuildOptions) => call<string | null>('render_colophon_preview', { ast, options }),
  exportHistory: (outDir: string) => call<ExportHistoryEntry[]>('export_history', { outDir }),
  exportEditionLineage: (outDir: string) => call<RegisteredEditionLineage>('export_edition_lineage', { outDir }),
  previewExportRecovery: (outDir: string, snapshot: string) =>
    call<RecoveryPreview>('preview_export_recovery', { outDir, snapshot }),
  auditRecoveryEpub: (reviewId: number) => call<RetainedEpubAudit>('audit_recovery_epub', { reviewId }),
  cancelExportRecovery: (reviewId: number) => call<void>('cancel_export_recovery', { reviewId }),
  recoverExportCopy: (outDir: string, snapshot: string, reviewId: number, expected: string) =>
    call<RecoveryResult>('recover_export_copy', { outDir, snapshot, reviewId, expected }),
  skillPlayground: (request: PlaygroundRequest): Promise<PlaygroundReport> =>
    isTauri()
      ? call<PlaygroundReport>('skill_playground', { request })
      : Promise.reject(new Error('Skills Playground requires desktop Studio. / 技能调试需要桌面版。')),
  printProof: (spec: PrintSpec, index: number) => call<PrintSpread>('print_proof', { spec, index }),
  /** 摄取文件为可编辑 AST。 */
  ingestBook: (path: string, headingPolicy?: 'markdown_atx_hierarchy') =>
    call<BookAst>('ingest_book', headingPolicy ? { path, headingPolicy } : { path }),
  inspectAtxNotes: (path: string) =>
    call<AtxNoteIntake>('ingest_book', { path, headingPolicy: 'markdown_atx_hierarchy', includeNoteReview: true }),
  previewImportNoteRelink: (generation: number, choice: ImportNoteRelinkChoice, current: BookAst['chapters'][number]) =>
    call<ImportNoteRelinkPreview>('preview_import_note_relink', { generation, choice, current }),
  confirmImportNoteRelink: (generation: number, previewId: number, current: BookAst['chapters'][number]) =>
    call<ImportNoteRelinkConfirmation>('confirm_import_note_relink', { generation, previewId, current }),
  inspectEpubDuplicateNotes: (path: string) =>
    call<import('./core/epubDuplicateNotes').EpubDuplicateNoteIntake>('inspect_epub_duplicate_notes', { path }),
  inspectEpubArt: (path: string) => isTauri()
    ? call<EpubIntake>('inspect_epub_art', { path })
    : Promise.reject(new Error('EPUB artwork inspection requires desktop Studio.')),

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

  copyRecentTrialEpub: (copyId: number, destination: string) => isTauri()
    ? call<{ path: string; bytes: number; blake3: string; publication_approved: false }>('copy_recent_trial_epub', { copyId, destination })
    : Promise.reject(new Error('Trial EPUB handoff requires native Desktop Studio.')),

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
  previewChapterSsml: (chapter: Omit<ChapterDto, 'word_count'>, language?: string) =>
    call<{ chapter_id: string; document: string }>('preview_chapter_ssml', { chapter, language }),
  structureEdit: (ast: BookAst, op: StructureOp) => call<BookAst>('structure_edit', { ast, op }),
};

export type { BlockDto };

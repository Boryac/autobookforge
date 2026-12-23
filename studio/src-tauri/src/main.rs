// AutoBookForge Studio —— Tauri v2 命令层。
// 仅做参数解包与类型转发，全部业务逻辑在 abf-studio-core（可脱离 Tauri 单测）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use abf_studio_core::{
    self as core, editing, AssetsReportDto, BookAst, BuildOptions, BuildReportDto, DiffPart,
    PreflightReport, VisualPreviewDto,
};

#[tauri::command]
async fn inspect_epub_art(path: String) -> Result<core::epub_art_review::EpubIntake, String> {
    tauri::async_runtime::spawn_blocking(move || core::epub_art_review::inspect_epub_art(&path))
        .await.map_err(|_| "Artwork inspection could not finish.".to_string())?
}

#[tauri::command]
async fn inspect_epub_duplicate_notes(
    path: String, relink: tauri::State<'_, core::atx_note_relink::AtxNoteRelinkHost>,
) -> Result<core::epub_note_review::EpubNoteIntake, String> {
    relink.begin_import()?;
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        tauri::async_runtime::spawn_blocking(move || whole_book_bundle::inspect_epub_duplicate_notes(&path))
            .await.map_err(|_| "EPUB note review could not finish.".to_string())?
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = path;
        Err("EPUB duplicate-note review requires Windows x64. Standard import is still available.".into())
    }
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum ImportIngestReply {
    Manuscript(BookAst),
    AtxNoteReview(core::markdown_import::AtxReviewIntake),
}

#[tauri::command]
fn ingest_book(
    path: String,
    heading_policy: Option<core::markdown_import::MarkdownImportPolicy>,
    include_note_review: Option<bool>,
    relink: tauri::State<'_, core::atx_note_relink::AtxNoteRelinkHost>,
) -> Result<ImportIngestReply, String> {
    let generation = relink.begin_import()?;
    let notes = include_note_review.unwrap_or(false);
    match heading_policy {
        None if notes => Err("Numeric note review requires explicit ATX Markdown import.".into()),
        None => core::ingest_book(&path).map(ImportIngestReply::Manuscript),
        Some(core::markdown_import::MarkdownImportPolicy::MarkdownAtxHierarchy) => {
            #[cfg(windows)]
            {
                use std::path::{Component, Path, Prefix};
                use windows::{core::PCWSTR, Win32::{Storage::FileSystem::GetDriveTypeW, System::WindowsProgramming::DRIVE_FIXED}};
                let drive = match Path::new(&path).components().next() {
                    Some(Component::Prefix(prefix)) => match prefix.kind() {
                        Prefix::Disk(letter) => letter,
                        _ => return Err("ATX import requires a fixed local drive.".into()),
                    },
                    _ => return Err("ATX import requires a fixed local drive.".into()),
                };
                let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
                if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
                    return Err("ATX import requires a fixed local drive.".into());
                }
            }
            if notes {
                core::markdown_import::inspect_atx_markdown_notes_and_ordinals_for_relink(&path, &relink, generation)
                    .map(ImportIngestReply::AtxNoteReview)
            } else {
                core::markdown_import::ingest_atx_markdown(&path).map(ImportIngestReply::Manuscript)
            }
        }
    }
}

#[tauri::command]
fn preview_import_note_relink(
    generation: u32, choice: core::atx_note_relink::NoteRelinkChoice, current: core::ChapterDto,
    host: tauri::State<'_, core::atx_note_relink::AtxNoteRelinkHost>,
) -> Result<core::atx_note_relink::NoteRelinkPreview, String> {
    host.preview(generation, choice, &current)
}

#[tauri::command]
fn confirm_import_note_relink(
    generation: u32, preview_id: u32, current: core::ChapterDto,
    host: tauri::State<'_, core::atx_note_relink::AtxNoteRelinkHost>,
) -> Result<core::atx_note_relink::NoteRelinkConfirmation, String> {
    host.confirm(generation, preview_id, &current)
}

#[tauri::command]
fn save_studio_draft(path: String, manuscript: BookAst, style: core::StoredDraftStyle) -> Result<String, String> {
    core::save_studio_draft(&path, manuscript, style)
}

#[tauri::command]
fn open_studio_draft(path: String) -> Result<core::StudioDraft, String> {
    core::open_studio_draft(&path)
}

#[tauri::command]
fn ingest_sample(id: String) -> Result<BookAst, String> {
    core::ingest_sample(&id)
}

#[tauri::command]
fn ingest_builtin_sample(sample_id: String) -> Result<BookAst, String> {
    let contents = match sample_id.as_str() {
        "river-notebook" => include_str!("../samples/river-notebook.json"),
        _ => return Err("未知的内置示例稿件".into()),
    };
    serde_json::from_str(contents).map_err(|_| "无法载入内置示例稿件".into())
}

#[tauri::command]
fn build_from_input(input: String, options: BuildOptions) -> Result<BuildReportDto, String> {
    core::build_from_input(&input, &options)
}

#[tauri::command]
fn build_from_bookfile(path: String, out: Option<String>) -> Result<BuildReportDto, String> {
    core::build_from_bookfile(&path, out)
}

#[tauri::command]
fn build_from_ast(
    window: tauri::WebviewWindow, trial: tauri::State<'_, core::StudioTrialHost>,
    ast: BookAst, options: BuildOptions,
) -> Result<BuildReportDto, String> {
    if window.label() != "main" { return Err("Studio export requires the main window".into()); }
    trial.build(&ast, &options)
}

#[tauri::command]
async fn copy_recent_trial_epub(
    window: tauri::WebviewWindow, trial: tauri::State<'_, core::StudioTrialHost>,
    copy_id: u32, destination: String,
) -> Result<core::StudioTrialCopy, String> {
    if window.label() != "main" { return Err("Trial handoff requires the main Studio window".into()); }
    let trial = trial.inner().clone();
    tauri::async_runtime::spawn_blocking(move || trial.copy(copy_id, std::path::Path::new(&destination)))
        .await.map_err(|_| "Trial copy did not finish.".to_string())?
}

#[tauri::command]
fn plan_assets(tier: String, chapters: usize, commercial: bool) -> Result<AssetsReportDto, String> {
    core::plan_assets(&tier, chapters, commercial)
}

#[tauri::command]
fn visual_preview(title: String, genre: Option<String>, palette: usize) -> VisualPreviewDto {
    core::visual_preview(&title, genre, palette)
}

#[tauri::command]
fn render_colophon_preview(ast: BookAst, options: BuildOptions) -> Result<Option<String>, String> {
    core::render_colophon_preview(&ast, &options)
}

#[tauri::command]
async fn preview_chapter_ssml(
    window: tauri::WebviewWindow, chapter: core::ChapterDto, language: Option<String>,
) -> Result<core::chapter_ssml::ChapterSsmlPreview, String> {
    if window.label() != "main" { return Err("chapter narration preview requires the main Studio window".into()); }
    tauri::async_runtime::spawn_blocking(move || core::chapter_ssml::preview(chapter, language))
        .await.map_err(|_| "chapter narration could not finish".to_string())?
}

#[tauri::command]
fn render_preview_html(ast: BookAst, options: BuildOptions) -> Result<String, String> {
    core::render_preview_html(&ast, &options)
}

#[tauri::command]
fn skill_playground(request: core::PlaygroundRequest) -> Result<core::PlaygroundReport, String> {
    core::skill_playground(&request)
}

#[tauri::command]
async fn export_history(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::EditionHistoryHost>, out_dir: String,
) -> Result<Vec<core::HistoryEntry>, String> {
    if window.label() != "main" { return Err("export history requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.history(&out_dir))
        .await.map_err(|_| "export history could not finish".to_string())?
}

#[tauri::command]
async fn export_edition_lineage(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::EditionHistoryHost>, out_dir: String,
) -> Result<core::RegisteredEditionLineage, String> {
    if window.label() != "main" { return Err("edition lineage requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.lineage(&out_dir))
        .await.map_err(|_| "edition lineage could not finish".to_string())?
}

#[tauri::command]
async fn preview_export_recovery(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ExportRecoveryHost>,
    out_dir: String, snapshot: String,
) -> Result<core::ExportRecoveryPreview, String> {
    if window.label() != "main" { return Err("recovery requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.preview(&out_dir, &snapshot))
        .await.map_err(|_| "export recovery inspection could not finish".to_string())?
}

#[tauri::command]
async fn audit_recovery_epub(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ExportRecoveryHost>, review_id: u32,
) -> Result<core::EpubPackageAudit, String> {
    if window.label() != "main" { return Err("retained EPUB audit requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.audit_epub(review_id))
        .await.map_err(|_| "retained EPUB audit could not finish".to_string())?
}

#[tauri::command]
fn cancel_export_recovery(window: tauri::WebviewWindow, host: tauri::State<'_, core::ExportRecoveryHost>, review_id: u32) {
    if window.label() == "main" { host.cancel(review_id); }
}

#[tauri::command]
async fn recover_export_copy(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ExportRecoveryHost>,
    out_dir: String, snapshot: String, review_id: u32, expected: String,
) -> Result<core::RecoveryResult, String> {
    if window.label() != "main" { return Err("recovery requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.recover(&out_dir, &snapshot, review_id, &expected))
        .await.map_err(|_| "verified export copy could not finish".to_string())?
}

#[tauri::command]
fn print_proof(spec: core::PrintSpec, index: u32) -> Result<core::PrintSpread, String> {
    core::print_proof(&spec, index)
}

#[tauri::command]
fn internal_quality_review(input_json: String) -> Result<core::QualityDossier, String> {
    core::internal_quality_review(&input_json)
}

#[tauri::command]
fn workspace_shelf(path: String) -> Result<core::ShelfCatalog, String> { core::workspace_shelf(&path) }

#[tauri::command]
fn workspace_shelf_details(path: String, id: String) -> Result<core::ShelfDetails, String> { core::workspace_shelf_details(&path, &id) }

#[tauri::command]
async fn workspace_shelf_preflight(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ShelfProofHost>,
    path: String, id: String,
) -> Result<core::ShelfSavedReview, String> {
    if window.label() != "main" { return Err("shelf preflight requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.preview(&path, &id))
        .await.map_err(|_| "saved book preflight could not finish".to_string())?
}

#[tauri::command]
fn workspace_shelf_cancel_proof(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ShelfProofHost>, confirmation_id: u32,
) {
    if window.label() == "main" { host.cancel(confirmation_id); }
}

#[tauri::command]
async fn workspace_shelf_build_epub_proof(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ShelfProofHost>,
    path: String, id: String, confirmation_id: u32,
) -> Result<core::ShelfEpubProofReceipt, String> {
    if window.label() != "main" { return Err("saved book proof requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.build(&path, &id, confirmation_id))
        .await.map_err(|_| "saved book proof could not finish".to_string())?
}

#[tauri::command]
fn workspace_shelf_forget_proof(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ShelfProofHost>, verification_id: u32,
) {
    if window.label() == "main" { host.forget_verification(verification_id); }
}

#[tauri::command]
async fn workspace_shelf_compare_epub_proofs(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ShelfProofHost>,
    path: String, id: String, earlier_id: u32, later_id: u32,
) -> Result<core::WorkspaceProofComparison, String> {
    if window.label() != "main" { return Err("saved book proof comparison requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.compare(&path, &id, earlier_id, later_id))
        .await.map_err(|_| "saved book proof comparison could not finish".to_string())?
}

#[tauri::command]
async fn workspace_shelf_verify_epub_proof(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::ShelfProofHost>,
    path: String, id: String, verification_id: u32,
) -> Result<core::WorkspaceProofVerification, String> {
    if window.label() != "main" { return Err("saved book proof verification requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.verify(&path, &id, verification_id))
        .await.map_err(|_| "saved book proof verification could not finish".to_string())?
}

#[tauri::command]
async fn workspace_starter_preview(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::WorkspaceStarterHost>,
    path: String, form: core::StarterForm,
) -> Result<core::StarterPreview, String> {
    if window.label() != "main" { return Err("project starter requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.preview(&path, form))
        .await.map_err(|_| "project starter review could not finish".to_string())?
}

#[tauri::command]
fn workspace_starter_cancel(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::WorkspaceStarterHost>, confirmation_id: u32,
) {
    if window.label() == "main" { host.cancel(confirmation_id); }
}

#[tauri::command]
async fn workspace_starter_create(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::WorkspaceStarterHost>,
    path: String, confirmation_id: u32,
) -> Result<core::StarterReceipt, String> {
    if window.label() != "main" { return Err("project starter requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.create(&path, confirmation_id))
        .await.map_err(|_| "project starter could not finish".to_string())?
}

#[tauri::command]
fn workspace_starter_cancel_open(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::WorkspaceStarterHost>, confirmation_id: u32,
) {
    if window.label() == "main" { host.cancel_open(confirmation_id); }
}

#[tauri::command]
async fn workspace_starter_open(
    window: tauri::WebviewWindow, host: tauri::State<'_, core::WorkspaceStarterHost>,
    path: String, confirmation_id: u32,
) -> Result<core::BookAst, String> {
    if window.label() != "main" { return Err("opening a starter requires the main Studio window".into()); }
    let host = host.inner().clone();
    tauri::async_runtime::spawn_blocking(move || host.open(&path, confirmation_id))
        .await.map_err(|_| "created starter could not be opened".to_string())?
}

#[tauri::command]
fn workspace_shelf_open(path: String, id: String) -> Result<BookAst, String> { core::workspace_shelf_open(&path, &id) }

#[tauri::command]
fn reader_compatibility(ast: BookAst, options: BuildOptions, fixture_json: Option<String>) -> Result<core::CompatMatrix, String> {
    core::reader_compatibility(&ast, &options, fixture_json.as_deref())
}

#[tauri::command]
fn preflight(ast: BookAst, options: BuildOptions) -> PreflightReport {
    core::preflight(&ast, &options)
}

#[tauri::command]
fn diff_text(original: String, revised: String) -> Vec<DiffPart> {
    core::diff_text(&original, &revised)
}

// ==== M3.5 编辑服务 ====

#[tauri::command]
fn proofread_text(
    ast: BookAst,
    options: editing::ProofreadOptionsDto,
) -> editing::ProofreadDto {
    editing::run_proofread(&ast, &options)
}

#[tauri::command]
fn apply_proof_patches(
    ast: BookAst,
    patches: Vec<editing::PatchApplyInput>,
) -> editing::ApplyPatchesResult {
    editing::apply_proof_patches(&ast, &patches)
}

#[tauri::command]
fn preflight_auto_fix(ast: BookAst, options: BuildOptions) -> editing::AutoFixResult {
    editing::preflight_auto_fix(&ast, &options)
}

#[tauri::command]
fn search_replace(ast: BookAst, request: editing::SearchRequest) -> editing::SearchReport {
    editing::search_replace(&ast, &request)
}

#[tauri::command]
fn template_catalog() -> Vec<core::TemplateInfoDto> {
    core::template_catalog()
}

#[tauri::command]
fn category_catalog() -> Vec<core::TemplateInfoDto> {
    core::category_catalog()
}

#[tauri::command]
fn a11y_report(ast: BookAst, options: BuildOptions) -> core::A11yReportDto {
    core::a11y_report(&ast, &options)
}

#[tauri::command]
fn export_review_package(ast: BookAst, options: editing::ProofreadOptionsDto) -> String {
    core::export_review_package(&ast, &options)
}

#[tauri::command]
fn project_semantic_diff(before: BookAst, after: BookAst) -> Result<core::BookSemanticDiff, String> {
    core::project_semantic_diff(&before, &after)
}

#[tauri::command]
fn book_bi(ast: BookAst) -> core::BookBiReport {
    core::book_bi(&ast)
}

#[tauri::command]
fn structure_edit(ast: BookAst, op: core::StructureOp) -> Result<BookAst, String> {
    core::structure_edit(&ast, &op)
}

type EditorialState<'a> = tauri::State<'a, std::sync::Mutex<core::StudioEditorialHost>>;

#[tauri::command]
fn studio_editorial_preview(request: core::StudioEditorialPreviewRequest, host: EditorialState<'_>) -> Result<core::EditorialPreview, String> {
    host.lock().map_err(|_| "The local editorial session is unavailable.".to_string())?.preview(request)
}

#[tauri::command]
fn studio_editorial_approve_selected(request: core::StudioEditorialApprovalRequest, host: EditorialState<'_>) -> Result<core::StudioEditorialResult, String> {
    Ok(host.lock().map_err(|_| "The local editorial session is unavailable.".to_string())?.approve_selection(request))
}

#[tauri::command]
fn studio_editorial_rollback_last(request: core::StudioEditorialRollbackRequest, host: EditorialState<'_>) -> Result<core::StudioEditorialResult, String> {
    Ok(host.lock().map_err(|_| "The local editorial session is unavailable.".to_string())?.rollback_last(request))
}

#[tauri::command]
fn studio_workbench_preview(
    window: tauri::WebviewWindow, request: core::StudioWorkbenchPreviewRequest, host: EditorialState<'_>,
) -> Result<core::EditorialPreview, String> {
    if window.label() != "main" { return Err("文本清洗仅可在 Studio 主窗口使用。".into()); }
    host.lock().map_err(|_| "本地文本清洗会话不可用。".to_string())?.preview_workbench(request)
}

#[tauri::command]
fn studio_workbench_approve_selected(
    window: tauri::WebviewWindow, request: core::StudioWorkbenchApprovalRequest, host: EditorialState<'_>,
) -> Result<core::StudioEditorialResult, String> {
    if window.label() != "main" { return Err("文本清洗仅可在 Studio 主窗口使用。".into()); }
    Ok(host.lock().map_err(|_| "本地文本清洗会话不可用。".to_string())?.approve_workbench(request))
}

#[tauri::command]
fn studio_workbench_preview_structure(
    window: tauri::WebviewWindow, request: core::StudioWorkbenchRollbackRequest, host: EditorialState<'_>,
) -> Result<core::BookAst, String> {
    if window.label() != "main" { return Err("文本清洗仅可在 Studio 主窗口使用。".into()); }
    host.lock().map_err(|_| "本地文本清洗会话不可用。".to_string())?.preview_workbench_structure(request)
}

#[tauri::command]
fn studio_workbench_rollback_last(
    window: tauri::WebviewWindow, request: core::StudioWorkbenchRollbackRequest, host: EditorialState<'_>,
) -> Result<core::StudioEditorialResult, String> {
    if window.label() != "main" { return Err("文本清洗仅可在 Studio 主窗口使用。".into()); }
    Ok(host.lock().map_err(|_| "本地文本清洗会话不可用。".to_string())?.rollback_workbench(request))
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod whole_book_bundle;

#[cfg(all(windows, target_arch = "x86_64"))]
mod whole_book_window;

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(all(windows, target_arch = "x86_64"))]
    let builder = builder
        .setup(|app| {
            whole_book_window::install(app);
            Ok(())
        })
        .on_page_load(whole_book_window::page_load);
    builder
        .manage(std::sync::Mutex::new(core::StudioEditorialHost::default()))
        .manage(core::ExportRecoveryHost::default())
        .manage(core::StudioTrialHost::default())
        .manage(core::EditionHistoryHost::default())
        .manage(core::ShelfProofHost::default())
        .manage(core::WorkspaceStarterHost::default())
        .manage(core::atx_note_relink::AtxNoteRelinkHost::default())
        .invoke_handler(tauri::generate_handler![
            ingest_book,
            preview_import_note_relink,
            confirm_import_note_relink,
            inspect_epub_art,
            inspect_epub_duplicate_notes,
            save_studio_draft,
            open_studio_draft,
            ingest_sample,
            template_catalog,
            category_catalog,
            a11y_report,
            export_review_package,
            book_bi,
            project_semantic_diff,
            structure_edit,
            ingest_builtin_sample,
            build_from_input,
            build_from_bookfile,
            build_from_ast,
            copy_recent_trial_epub,
            plan_assets,
            visual_preview,
            render_preview_html,
            preview_chapter_ssml,
            render_colophon_preview,
            print_proof,
            skill_playground,
            export_history,
            export_edition_lineage,
            preview_export_recovery,
            audit_recovery_epub,
            cancel_export_recovery,
            recover_export_copy,
            preflight,
            workspace_shelf,
            workspace_shelf_details,
            workspace_shelf_preflight,
            workspace_shelf_cancel_proof,
            workspace_shelf_build_epub_proof,
            workspace_shelf_forget_proof,
            workspace_shelf_verify_epub_proof,
            workspace_shelf_compare_epub_proofs,
            workspace_starter_preview,
            workspace_starter_cancel,
            workspace_starter_create,
            workspace_starter_cancel_open,
            workspace_starter_open,
            workspace_shelf_open,
            reader_compatibility,
            internal_quality_review,
            diff_text,
            studio_editorial_preview,
            studio_editorial_approve_selected,
            studio_editorial_rollback_last,
            studio_workbench_preview,
            studio_workbench_approve_selected,
            studio_workbench_preview_structure,
            studio_workbench_rollback_last,
            proofread_text,
            apply_proof_patches,
            preflight_auto_fix,
            search_replace,
        ])
        .run(tauri::generate_context!())
        .expect("AutoBookForge Studio 启动失败");
}

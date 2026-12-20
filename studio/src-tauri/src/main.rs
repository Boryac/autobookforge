// AutoBookForge Studio —— Tauri v2 命令层。
// 仅做参数解包与类型转发，全部业务逻辑在 abf-studio-core（可脱离 Tauri 单测）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use abf_studio_core::{
    self as core, editing, AssetsReportDto, BookAst, BuildOptions, BuildReportDto, DiffPart,
    PreflightReport, VisualPreviewDto,
};

#[tauri::command]
fn ingest_book(path: String) -> Result<BookAst, String> {
    core::ingest_book(&path)
}

#[tauri::command]
fn ingest_sample(id: String) -> Result<BookAst, String> {
    core::ingest_sample(&id)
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
fn build_from_ast(ast: BookAst, options: BuildOptions) -> Result<BuildReportDto, String> {
    core::build_from_ast(&ast, &options)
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
fn render_preview_html(ast: BookAst, options: BuildOptions) -> Result<String, String> {
    core::render_preview_html(&ast, &options)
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
fn book_bi(ast: BookAst) -> core::BookBiReport {
    core::book_bi(&ast)
}

#[tauri::command]
fn structure_edit(ast: BookAst, op: core::StructureOp) -> Result<BookAst, String> {
    core::structure_edit(&ast, &op)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            ingest_book,
            ingest_sample,
            template_catalog,
            category_catalog,
            a11y_report,
            export_review_package,
            book_bi,
            structure_edit,
            build_from_input,
            build_from_bookfile,
            build_from_ast,
            plan_assets,
            visual_preview,
            render_preview_html,
            preflight,
            diff_text,
            proofread_text,
            apply_proof_patches,
            preflight_auto_fix,
            search_replace,
        ])
        .run(tauri::generate_context!())
        .expect("AutoBookForge Studio 启动失败");
}

// AutoBookForge Studio —— Tauri v2 命令层。
// 仅做参数解包与类型转发，全部业务逻辑在 abf-studio-core（可脱离 Tauri 单测）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use abf_studio_core::{
    self as core, AssetsReportDto, BookAst, BuildOptions, BuildReportDto, DiffPart, PreflightReport,
    VisualPreviewDto,
};

#[tauri::command]
fn ingest_book(path: String) -> Result<BookAst, String> {
    core::ingest_book(&path)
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

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            ingest_book,
            ingest_builtin_sample,
            build_from_input,
            build_from_bookfile,
            build_from_ast,
            plan_assets,
            visual_preview,
            render_preview_html,
            preflight,
            diff_text,
        ])
        .run(tauri::generate_context!())
        .expect("AutoBookForge Studio 启动失败");
}

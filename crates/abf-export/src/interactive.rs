//! 离线互动阅读 HTML：原生折叠问答、词条和分支跳读（PRD #47 的 Web 基础）。
//! 不使用脚本或远程素材；打印时自动输出静态题目与分支编号。

use abf_ir::Book;
use abf_layout::LayoutSettings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

use crate::html::{escape_html, render_chapter_fragment};
use crate::ExportError;

/// 允许的互动内容。题目答案使用从零开始的选项序号。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Interaction {
    Quiz { prompt: String, choices: Vec<String>, answer: usize, explanation: String },
    Glossary { term: String, definition: String },
    Branch { prompt: String, choices: Vec<BranchChoice> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchChoice {
    pub label: String,
    pub target_chapter_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterInteraction {
    pub chapter_id: String,
    pub interaction: Interaction,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InteractiveError {
    #[error("互动书需要书名及至少一章")]
    MissingBook,
    #[error("章节 ID 为空或重复：{0}")]
    AmbiguousChapter(String),
    #[error("互动内容指向不存在的章节：{0}")]
    UnknownChapter(String),
    #[error("互动内容不完整或选项无效，所在章节：{0}")]
    InvalidInteraction(String),
}

/// An actual standalone, scriptless offline HTML artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractiveReport {
    pub path: PathBuf,
    pub bytes: u64,
}

const MAX_INTERACTIVE_SOURCE: usize = 2 * 1024 * 1024;
const MAX_INTERACTIVE_OUTPUT: usize = 64 * 1024 * 1024;

fn strict_offline_inputs(book: &Book, supplements: &[ChapterInteraction], lang: &str) -> Result<(), ExportError> {
    let invalid = |reason: &str| ExportError::Layout(format!("互动书：{reason}"));
    if book.chapters.len() > 4096 || book.total_blocks() > 50_000 || supplements.len() > 4096 {
        return Err(invalid("章节、段落或互动项数量超出离线单文件上限"));
    }
    let lang = if lang.trim().is_empty() { book.meta.language.as_deref().unwrap_or("zh-CN") } else { lang };
    if lang.len() > 63
        || !lang.split('-').all(|s| (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        || !lang.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
    {
        return Err(invalid("语言标识格式无效"));
    }
    let mut input_bytes = book.meta.title.len();
    let mut charge = |value: &str| -> Result<(), ExportError> {
        input_bytes = input_bytes.saturating_add(value.len());
        if input_bytes > MAX_INTERACTIVE_SOURCE { return Err(invalid("书稿及互动文本超过 2 MiB")); }
        Ok(())
    };
    for ch in &book.chapters {
        if ch.id.len() > 256 || ch.id.chars().any(char::is_control) {
            return Err(invalid("章节 ID 无效"));
        }
        charge(&ch.id)?;
        charge(&ch.title)?;
        for block in &ch.blocks {
            charge(&block.text)?;
            if let Some(value) = &block.translation { charge(value)?; }
        }
    }
    let valid_choice = |s: &str| !s.trim().is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control);
    for item in supplements {
        charge(&item.chapter_id)?;
        match &item.interaction {
            Interaction::Quiz { prompt, choices, explanation, .. } => {
                if choices.len() > 32 { return Err(invalid("题目最多 32 个选项")); }
                charge(prompt)?;
                charge(explanation)?;
                let mut unique = BTreeSet::new();
                for choice in choices {
                    if !valid_choice(choice) || !unique.insert(choice.trim()) {
                        return Err(invalid("题目的选项为空、重复或超出长度上限"));
                    }
                    charge(choice)?;
                }
            }
            Interaction::Glossary { term, definition } => {
                charge(term)?;
                charge(definition)?;
            }
            Interaction::Branch { prompt, choices } => {
                if choices.len() > 32 { return Err(invalid("分支最多 32 个选项")); }
                charge(prompt)?;
                let mut labels = BTreeSet::new();
                let mut targets = BTreeSet::new();
                for choice in choices {
                    if !valid_choice(&choice.label) || !labels.insert(choice.label.trim())
                        || !targets.insert(&choice.target_chapter_id)
                    {
                        return Err(invalid("分支标签或目标无效、重复"));
                    }
                    charge(&choice.label)?;
                    charge(&choice.target_chapter_id)?;
                }
            }
        }
    }
    Ok(())
}

static NEXT_INTERACTIVE_TEMP: AtomicU64 = AtomicU64::new(0);

struct InteractiveTemp(PathBuf);

impl Drop for InteractiveTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(crate) fn publish_html(out: &Path, html: &[u8]) -> std::io::Result<()> {
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    if out.file_name().is_none() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "互动书输出路径必须有文件名"));
    }
    for _ in 0..64 {
        let id = NEXT_INTERACTIVE_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".abf-interactive-{}-{id}.tmp", std::process::id()));
        if path == out { continue; }
        let mut staged = match File::create_new(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        };
        let cleanup = InteractiveTemp(path);
        let result = staged.write_all(html).and_then(|_| staged.sync_all());
        drop(staged);
        result?;
        // Link the fully written staged file atomically and never replace any
        // existing destination or symlink. No placeholder/partial artifact remains.
        return std::fs::hard_link(&cleanup.0, out);
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "互动书临时文件均已占用"))
}

/// Write a self-contained HTML file with native quiz answers, glossaries, chapter
/// branches and print fallbacks. Invalid data is rejected before creating any
/// output. Explicit paths require an existing directory and a filesystem that
/// supports hard links; files never overwrite.
pub fn export_interactive_book(
    book: &Book,
    supplements: &[ChapterInteraction],
    settings: &LayoutSettings,
    lang: &str,
    out: &Path,
) -> Result<InteractiveReport, ExportError> {
    strict_offline_inputs(book, supplements, lang)?;
    let html = render_interactive_book(book, supplements, settings, lang)
        .map_err(|err| ExportError::Layout(err.to_string()))?;
    if html.len() > MAX_INTERACTIVE_OUTPUT {
        return Err(ExportError::Layout("互动 HTML 超过离线单文件上限".into()));
    }
    publish_html(out, html.as_bytes())?;
    Ok(InteractiveReport { path: out.to_path_buf(), bytes: html.len() as u64 })
}

fn row(out: &mut String, args: std::fmt::Arguments<'_>) {
    out.write_fmt(args).expect("writing to String is infallible");
    out.push('\n');
}

/// Render an explicit interactive edition as one standalone HTML document.
/// Manuscript strings are text, never raw HTML or executable code. Branch URLs are generated anchors.
pub fn render_interactive_book(
    book: &Book,
    supplements: &[ChapterInteraction],
    settings: &LayoutSettings,
    lang: &str,
) -> Result<String, InteractiveError> {
    render_interactive_book_with_links(book, supplements, settings, lang, &[])
}

/// Explicitly add publisher links to a Web edition. URLs are only opened on reader activation.
pub fn render_interactive_book_with_links(
    book: &Book,
    supplements: &[ChapterInteraction],
    settings: &LayoutSettings,
    lang: &str,
    links: &[crate::PublisherLink],
) -> Result<String, InteractiveError> {
    if book.meta.title.trim().is_empty() || book.chapters.is_empty() {
        return Err(InteractiveError::MissingBook);
    }
    let mut ids = BTreeMap::new();
    for (i, chapter) in book.chapters.iter().enumerate() {
        if chapter.id.trim().is_empty() || ids.insert(chapter.id.as_str(), i + 1).is_some() {
            return Err(InteractiveError::AmbiguousChapter(chapter.id.clone()));
        }
    }

    let found = |id: &str| ids.get(id).copied().ok_or_else(|| InteractiveError::UnknownChapter(id.to_owned()));
    let has_text = |s: &str| !s.trim().is_empty();
    let mut chapter_items = vec![Vec::new(); book.chapters.len()];
    for item in supplements {
        let index = found(&item.chapter_id)? - 1;
        let valid = match &item.interaction {
            Interaction::Quiz { prompt, choices, answer, explanation: _ } => {
                has_text(prompt) && choices.len() >= 2 && *answer < choices.len()
                    && choices.iter().all(|s| has_text(s))
            }
            Interaction::Glossary { term, definition } => has_text(term) && has_text(definition),
            Interaction::Branch { prompt, choices } => {
                for c in choices {
                    found(&c.target_chapter_id)?;
                }
                has_text(prompt) && choices.len() >= 2 && choices.iter().all(|c| has_text(&c.label))
            }
        };
        if !valid {
            return Err(InteractiveError::InvalidInteraction(item.chapter_id.clone()));
        }
        chapter_items[index].push(&item.interaction);
    }

    let title = escape_html(&book.meta.title);
    let lang = if lang.trim().is_empty() { book.meta.language.as_deref().unwrap_or("zh-CN") } else { lang };
    let mut out = format!(
        r#"<!doctype html><html lang="{}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"><title>{title}</title><style>body{{max-width:65ch;margin:auto;padding:1rem;line-height:1.6;font-family:system-ui,sans-serif}}section{{margin-block:2rem}}details{{margin-block:1rem;padding:.5rem;border:1px solid #666}}summary{{cursor:pointer}}:focus-visible{{outline:3px solid #1456bd;outline-offset:3px}}.print-only{{display:none}}@media print{{.screen-only{{display:none}}.print-only{{display:block}}}}</style></head><body><header><h1>{title}</h1></header><nav aria-label="目录"><ol>"#,
        escape_html(lang)
    );
    for (i, chapter) in book.chapters.iter().enumerate() {
        row(&mut out, format_args!(r##"<li><a href="#chapter-{}">{}</a></li>"##, i + 1, escape_html(&chapter.title)));
    }
    out.push_str("</ol></nav><main>\n");
    for (i, chapter) in book.chapters.iter().enumerate() {
        row(&mut out, format_args!(r#"<section id="chapter-{}" aria-labelledby="chapter-heading-{}"><h2 id="chapter-heading-{}">{} · {}</h2>"#, i + 1, i + 1, i + 1, i + 1, escape_html(&chapter.title)));
        out.push_str(&render_chapter_fragment(chapter, settings, i));
        for item in &chapter_items[i] {
            match item {
                Interaction::Quiz { prompt, choices, answer, explanation } => {
                    row(&mut out, format_args!("<section><h3>自测：{}</h3><ol>", escape_html(prompt)));
                    for c in choices {
                        row(&mut out, format_args!("<li>{}</li>", escape_html(c)));
                    }
                    row(&mut out, format_args!(r#"</ol><details class="screen-only"><summary>查看答案</summary><p>{} · {}</p><p>{}</p></details></section>"#, answer + 1, escape_html(&choices[*answer]), escape_html(explanation)));
                }
                Interaction::Glossary { term, definition } => {
                    let (term, definition) = (escape_html(term), escape_html(definition));
                    row(&mut out, format_args!(r#"<details class="screen-only"><summary>{term}</summary><p>{definition}</p></details><dl class="print-only"><dt>{term}</dt><dd>{definition}</dd></dl>"#));
                }
                Interaction::Branch { prompt, choices } => {
                    row(&mut out, format_args!("<section><h3>{}</h3><ul>", escape_html(prompt)));
                    for choice in choices {
                        let target = found(&choice.target_chapter_id)?;
                        row(&mut out, format_args!(r##"<li><a class="screen-only" href="#chapter-{target}">{}</a><span class="print-only">{}（转至第 {target} 节）</span></li>"##, escape_html(&choice.label), escape_html(&choice.label)));
                    }
                    out.push_str("</ul></section>\n");
                }
            }
        }
        out.push_str("</section>\n");
    }
    if !links.is_empty() {
        out.push_str("<div class=\"screen-only\">");
        out.push_str(&crate::render_publisher_links(links, false));
        out.push_str("</div><div class=\"print-only\">");
        out.push_str(&crate::render_publisher_links(links, true));
        out.push_str("</div>");
    }
    out.push_str("</main></body></html>\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn fixture() -> Book {
        let mut book = Book::new(BookMeta { title: "读书 <测试>".into(), ..BookMeta::default() });
        let mut one = Chapter::new("one", "第一节");
        one.push(Block::paragraph("原文。[^1]"));
        one.push(Block::paragraph("[^1] 说法来源。"));
        book.push(one);
        book.push(Chapter::new("two", "第二节"));
        book
    }

    #[test]
    fn emits_native_quiz_and_branch_navigation_with_safe_print_fallback() {
        let items = [
            ChapterInteraction { chapter_id: "one".into(), interaction: Interaction::Quiz {
                prompt: "<script>alert(1)</script>".into(), choices: vec!["错".into(), "对".into()],
                answer: 1, explanation: "解释 & 来源".into(),
            }},
            ChapterInteraction { chapter_id: "one".into(), interaction: Interaction::Glossary {
                term: "词条".into(), definition: "释义".into(),
            }},
            ChapterInteraction { chapter_id: "one".into(), interaction: Interaction::Branch {
                prompt: "继续阅读".into(), choices: vec![
                    BranchChoice { label: "前进".into(), target_chapter_id: "two".into() },
                    BranchChoice { label: "重读".into(), target_chapter_id: "one".into() },
                ],
            }},
        ];
        let html = render_interactive_book(&fixture(), &items, &LayoutSettings::default(), "zh-CN").unwrap();
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<script"));
        assert!(html.contains("<summary>查看答案</summary>"));
        assert!(html.contains("2 · 对"));
        assert!(html.contains("解释 &amp; 来源"));
        assert!(html.contains(r#"<dl class="print-only"><dt>词条</dt><dd>释义</dd></dl>"#));
        assert!(html.contains(r##"href="#chapter-2">前进</a>"##));
        assert!(html.contains(r#"class="print-only">前进（转至第 2 节）"#));
        assert!(html.contains(r#"id="chapter-2""#));
        assert!(html.contains("说法来源。"));
    }

    #[test]
    fn exports_real_offline_file_and_refuses_existing_destination() {
        let dir = std::env::temp_dir().join(format!("abf_interactive_{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let p = dir.join("book.html");
        let item = ChapterInteraction {
            chapter_id: "one".into(),
            interaction: Interaction::Glossary { term: "<script>词语".into(), definition: "释义 & 例子".into() },
        };
        let settings = LayoutSettings::default();
        let report = export_interactive_book(&fixture(), std::slice::from_ref(&item), &settings, "zh-CN", &p).unwrap();
        let html = std::fs::read_to_string(&p).unwrap();
        assert_eq!(report.path, p);
        assert_eq!(report.bytes, html.len() as u64);
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<summary>&lt;script&gt;词语</summary>"));
        assert!(html.contains("释义 &amp; 例子"));
        assert!(html.contains(r#"<dl class="print-only">"#));
        assert!(!html.contains("<script") && !html.contains("https://"));
        assert!(export_interactive_book(&fixture(), &[item], &settings, "zh-CN", &p).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), html);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_file(p).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn rejects_repeated_choices_and_excess_text_before_file_creation() {
        let p = std::env::temp_dir().join(format!("abf_interactive_reject_{}.html", std::process::id()));
        let mut item = ChapterInteraction {
            chapter_id: "one".into(),
            interaction: Interaction::Quiz {
                prompt: "请选择".into(), choices: vec!["甲".into(), " 甲 ".into()],
                answer: 1, explanation: String::new(),
            },
        };
        let settings = LayoutSettings::default();
        assert!(export_interactive_book(&fixture(), std::slice::from_ref(&item), &settings, "", &p).is_err());
        assert!(!p.exists());
        item.interaction = Interaction::Glossary { term: "词".into(), definition: "x".repeat(MAX_INTERACTIVE_SOURCE + 1) };
        assert!(export_interactive_book(&fixture(), &[item], &settings, "", &p).is_err());
        assert!(!p.exists());
    }

    #[test]
    fn rejects_invalid_answers_and_unresolved_branches() {
        let mut item = ChapterInteraction { chapter_id: "one".into(), interaction: Interaction::Quiz {
            prompt: "题目".into(), choices: vec!["1".into(), "2".into()], answer: 2, explanation: String::new()
        }};
        assert_eq!(render_interactive_book(&fixture(), std::slice::from_ref(&item), &LayoutSettings::default(), ""), Err(InteractiveError::InvalidInteraction("one".into())));
        item.interaction = Interaction::Branch { prompt: "分支".into(), choices: vec![
            BranchChoice { label: "不存在".into(), target_chapter_id: "missing".into() },
            BranchChoice { label: "返回".into(), target_chapter_id: "one".into() },
        ]};
        assert_eq!(render_interactive_book(&fixture(), &[item], &LayoutSettings::default(), ""), Err(InteractiveError::UnknownChapter("missing".into())));
    }
}

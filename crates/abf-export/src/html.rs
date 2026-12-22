//! Book IR → XHTML 渲染（EPUB 章节文档与打印 HTML 共用）。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use abf_ir::{Block, BlockKind, Book};
use abf_layout::{classify, BlockClass, LayoutSettings};
use regex::Regex;

#[path = "chapter_openers.rs"]
pub(crate) mod chapter_openers;
#[path = "gallery_index.rs"]
mod gallery_index;
#[path = "note_diagnostics.rs"]
pub(crate) mod note_diagnostics;
#[path = "note_relink.rs"]
pub(crate) mod note_relink;

/// HTML 文本转义。
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

pub(crate) fn noteref_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\^(\d+)\]").expect("noteref 正则编译失败"))
}

/// 把正文中的 `[^n]` 标记替换为 EPUB noteref 双向跳转锚点（章节内唯一 id）。
pub fn substitute_noterefs(escaped: &str, chapter_index: usize) -> String {
    noteref_re()
        .replace_all(escaped, |caps: &regex::Captures| {
            let n = &caps[1];
            format!(
                "<a class=\"abf-noteref\" epub:type=\"noteref\" id=\"ref-ch{chapter_index}-{n}\" href=\"#fn-ch{chapter_index}-{n}\"><sup>{n}</sup></a>"
            )
        })
        .into_owned()
}

/// 解析注释块的编号与正文：`[^3] 内容` → (3, 内容)；`注：内容` → (None, 内容)。
fn parse_note(text: &str) -> (Option<u32>, &str) {
    if let Some(caps) = noteref_re().captures(text) {
        if caps.get(0).map(|m| m.start()) == Some(0) {
            if let Ok(n) = caps[1].parse::<u32>() {
                let rest = text[caps.get(0).unwrap().end()..].trim_start();
                return (Some(n), rest.strip_prefix([':', '：']).unwrap_or(rest).trim_start());
            }
        }
    }
    for prefix in ["注：", "注:"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            return (None, rest.trim_start());
        }
    }
    (None, text)
}

/// Placement of recognized note definitions. Existing callers use chapter notes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AnnotationPlacement {
    #[default]
    ChapterNotes,
    BookEndnotes,
}

pub(crate) struct ChapterNotePlan<'a> {
    pub body_blocks: Vec<(usize, &'a abf_ir::Block)>,
    pub notes: Vec<(u32, &'a str)>,
    pub assigned: BTreeSet<u32>,
}

pub(crate) fn chapter_note_plan<'a>(chapter: &'a abf_ir::Chapter, settings: &LayoutSettings) -> ChapterNotePlan<'a> {
    let mut definitions = Vec::new();
    let mut body_blocks = Vec::new();
    for (i, block) in chapter.blocks.iter().enumerate() {
        let (explicit, text) = parse_note(&block.text);
        if explicit.is_some() || matches!(classify(block, settings), BlockClass::Special) {
            if !text.trim().is_empty() {
                definitions.push((explicit, text));
            }
        } else {
            body_blocks.push((i, block));
        }
    }
    // Reserve explicit note numbers independent of where the first reference appeared.
    let mut reserved: BTreeSet<u32> = definitions.iter().filter_map(|(n, _)| *n).collect();
    let mut assigned = BTreeSet::new();
    let mut next = 1;
    let notes: Vec<_> = definitions.into_iter().map(|(explicit, text)| {
        let n = if let Some(n) = explicit.filter(|n| assigned.insert(*n)) {
            n
        } else {
            while reserved.contains(&next) {
                next += 1;
            }
            reserved.insert(next);
            assigned.insert(next);
            next
        };
        (n, text)
    }).collect();
    ChapterNotePlan { body_blocks, notes, assigned }
}

const ENGLISH_ENDNOTES_TITLE: &str = "Endnotes";

fn chapter_parts(
    chapter: &abf_ir::Chapter,
    settings: &LayoutSettings,
    index: usize,
    placement: AnnotationPlacement,
    cross_file: bool,
    anchors: BlockAnchors,
    editorial: Option<&crate::editorial::EditorialPlan<'_>>,
    figures: Option<&crate::editorial_figures::PreparedFigures<'_>>,
    candidate: Option<&crate::premium_candidate::Candidate>,
    openers: Option<&chapter_openers::PreparedChapterOpeners<'_>>,
    classical: Option<abf_layout::classical_plan::ResolvedClassicalChapter>,
    gallery: Option<(&gallery_index::GalleryIndex<'_>, &str)>,
    locale: Option<&BilingualSpanLocale<'_>>,
    english_endnotes: bool,
) -> (String, String) {
    let ChapterNotePlan { body_blocks, notes, assigned } = chapter_note_plan(chapter, settings);

    let target = if cross_file { "endnotes.xhtml" } else { "" };
    let return_file = if cross_file { format!("chapter-{index:03}.xhtml") } else { String::new() };
    let mut backlinks: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut resolve = |escaped: &str| {
        noteref_re().replace_all(escaped, |caps: &regex::Captures| {
            let Ok(n) = caps[1].parse::<u32>() else { return caps[0].to_owned() };
            if !assigned.contains(&n) {
                return caps[0].to_owned();
            }
            let ids = backlinks.entry(n).or_default();
            let id = if ids.is_empty() { format!("ref-ch{index}-{n}") } else {
                format!("ref-ch{index}-{n}-{}", ids.len() + 1)
            };
            ids.push(id.clone());
            format!("<a class=\"abf-noteref\" epub:type=\"noteref\" role=\"doc-noteref\" id=\"{id}\" href=\"{target}#fn-ch{index}-{n}\"><sup>{n}</sup></a>")
        }).into_owned()
    };
    let mut body = String::new();
    let opening_heading = (figures.is_some() || candidate.is_some()).then(|| body_blocks.first()).flatten()
        .filter(|(_, block)| matches!(block.kind, abf_ir::BlockKind::Heading { .. }))
        .map(|(block_index, _)| *block_index);
    if let Some(candidate) = candidate.filter(|_| opening_heading.is_none()) {
        body.push_str(&candidate.fallback_opener(&chapter.title));
    } else if figures.is_some() && opening_heading.is_none() {
        let title = format!("<p class=\"abf-figure-opener-title\">{}</p>", escape_html(&chapter.title));
        body.push_str(&crate::editorial_figures::chapter_header(index, &title));
    }
    if index == 0 && opening_heading.is_none() {
        if let Some((gallery, lang)) = gallery { body.push_str(&gallery.nav(lang)); }
    }
    let margin_pair = |first: &Block, second: &Block| {
        figures.is_none() && openers.is_none()
            && candidate.is_some_and(|plan| plan.margin_pair(first, second))
            && matches!(classify(first, settings), BlockClass::Paragraph)
    };
    for (visible_index, &(block_index, block)) in body_blocks.iter().enumerate() {
        if body_blocks.get(visible_index + 1).is_some_and(|(next_index, next)| {
            block_index.checked_add(1) == Some(*next_index) && margin_pair(block, next)
        }) {
            body.push_str("<div class=\"abf-margin-pair\">\n");
        }
        let mut rendered = if locale.is_none() && candidate.is_some_and(|plan| plan.hanging_verse_lines) {
            hanging_verse(block, &mut resolve)
        } else { None }.unwrap_or_else(|| block_with_notes_and_locale(block, settings, &mut resolve, locale));
        if let Some(with_cue) = candidate.and_then(|plan| plan.stage_manuscript_dialogue(block, &rendered)) {
            rendered = with_cue;
        }
        let role_class = if classical.is_some_and(|role| role.stanza_block_index == Some(block_index)) {
            Some(" abf-classical-stanza")
        } else if candidate.is_some_and(|plan| plan.dialogue_reading_turns.iter().any(|(id, index)| id == &chapter.id && *index == block_index)) {
            Some(" abf-dialogue-reading-width")
        } else if candidate.is_some_and(|plan| plan.is_system_message(block)) {
            Some(" abf-narrative-system")
        } else if block_index == 1 && candidate.is_some_and(|plan| plan.travel_signature(chapter)) {
            Some(" abf-travel-signature")
        } else {
            candidate.and_then(|plan| plan.case_role(block).or_else(|| plan.specimen_role(block)).or_else(|| plan.dossier_role(block)).or_else(|| plan.handbook_role(block)).or_else(|| plan.portrait_role(block)).or_else(|| plan.crest_role(block)).or_else(|| {
                let authored_opening = block_index == 1 && opening_heading == Some(0)
                    && chapter.blocks.first().is_some_and(|head| matches!(head.kind, abf_ir::BlockKind::Heading { level: 1 }));
                plan.article_abstract_role(block, authored_opening)
            }))
        };
        if let Some(role_class) = role_class {
            if let Some(pos) = rendered.find(" class=\"") {
                let start = pos + " class=\"".len();
                if let Some(end) = rendered[start..].find('"') {
                    rendered.insert_str(start + end, role_class);
                }
            }
        }
        if editorial.is_some_and(|plan| plan.system_class(block)) {
            if let Some(pos) = rendered.find(" class=\"") {
                rendered.insert_str(pos + " class=\"".len(), "abf-editorial-system ");
            }
        }
        if matches!(anchors, BlockAnchors::Sections) && matches!(block.kind, BlockKind::Heading { level: 2 | 3 }) {
            let id = crate::epub_sections::fragment(index, block_index);
            rendered.insert_str(3, &format!(" id=\"{id}\""));
        }
        if matches!(anchors, BlockAnchors::Media) && (!block.text.trim().is_empty()
            || block.translation.as_deref().is_some_and(|t| !t.trim().is_empty()))
        {
            let anchor = crate::media_overlay::block_anchor(index, block_index);
            let tag_end = rendered.find('>').expect("block renderer starts with an opening tag");
            rendered.insert_str(tag_end, &format!(" id=\"{anchor}\""));
        }
        if opening_heading == Some(block_index) {
            if let Some(opener_art) = openers.and_then(|edition| edition.before_heading(index, block_index, candidate.is_some_and(|plan| plan.wide_picture_stage()))) {
                let opener_art = if let Some((gallery, lang)) = gallery {
                    gallery.attach(index, block_index, gallery_index::GalleryKind::Opener, opener_art, lang)
                } else { opener_art };
                body.push_str(&opener_art);
            }
            if let Some(candidate) = candidate {
                body.push_str(&candidate.opener(&rendered));
            } else {
                body.push_str(&crate::editorial_figures::chapter_header(index, &rendered));
            }
            if index == 0 {
                if let Some((gallery, lang)) = gallery { body.push_str(&gallery.nav(lang)); }
            }
        } else {
            body.push_str(&rendered);
        }
        if let Some(figure) = figures.and_then(|f| f.after_block(index, block_index, candidate.is_some_and(|plan| plan.caption_companion()), candidate.is_some_and(|plan| plan.compact_waves_credit))) {
            if figures.is_some_and(|plan| plan.starts_editorial_pair(index, block_index)) {
                body.push_str("<div class=\"abf-editorial-plate-companion\">");
            }
            let figure = if let Some((gallery, lang)) = gallery {
                gallery.attach(index, block_index, gallery_index::GalleryKind::Body, figure, lang)
            } else { figure };
            body.push_str(&figure);
        }
        if figures.is_some_and(|plan| plan.ends_editorial_pair(index, block_index)) {
            body.push_str("</div>");
        }
        body.push('\n');
        if visible_index.checked_sub(1).is_some_and(|previous| {
            let (previous_index, first) = body_blocks[previous];
            previous_index.checked_add(1) == Some(block_index) && margin_pair(first, block)
        }) {
            body.push_str("</div>\n");
        }
    }
    let mut endnotes = String::new();
    for (n, text) in notes {
        let escaped = escape_html(text);
        let text = noteref_re().replace_all(&escaped, |caps: &regex::Captures| {
            let Ok(other) = caps[1].parse::<u32>() else { return caps[0].to_owned() };
            if !assigned.contains(&other) || other == n { return caps[0].to_owned(); }
            format!("<a href=\"#fn-ch{index}-{other}\">[{other}]</a>")
        });
        let semantics = if placement == AnnotationPlacement::ChapterNotes { " epub:type=\"footnote\" role=\"doc-footnote\"" } else { "" };
        endnotes.push_str(&format!("<aside class=\"abf-footnote\" {semantics} id=\"fn-ch{index}-{n}\"><span class=\"abf-footnote-num\">[{n}]</span> {text}"));
        for (i, id) in backlinks.get(&n).into_iter().flatten().enumerate() {
            let label = if english_endnotes {
                format!("Return to note reference {}", i + 1)
            } else {
                format!("返回正文第 {} 处注释引用", i + 1)
            };
            endnotes.push_str(&format!(" <a class=\"abf-note-backlink\" role=\"doc-backlink\" aria-label=\"{label}\" href=\"{return_file}#{id}\">↩{}</a>", i + 1));
        }
        endnotes.push_str("</aside>\n");
    }
    (body, endnotes)
}

fn append_chapter_notes(body: &mut String, notes: &str) {
    if !notes.is_empty() {
        body.push_str("<h3 class=\"abf-footnotes-title\">注释</h3>\n");
        body.push_str(notes);
    }
}

fn append_book_notes(notes: &mut String, chapter: &abf_ir::Chapter, rendered: &str) {
    if !rendered.is_empty() {
        notes.push_str(&format!("<section><h3>{}</h3>\n{rendered}</section>\n", escape_html(&chapter.title)));
    }
}

fn book_notes_fragment(notes: &str, english_endnotes: bool) -> String {
    if english_endnotes {
        return format!("<section epub:type=\"endnotes\" role=\"doc-endnotes\" aria-labelledby=\"abf-endnotes-title\"><h2 id=\"abf-endnotes-title\">{ENGLISH_ENDNOTES_TITLE}</h2>\n{notes}</section>\n");
    }
    format!("<section epub:type=\"endnotes\" role=\"doc-endnotes\"><h2>全书尾注</h2>\n{notes}</section>\n")
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
}

/// 从已转义串尾部剥离连续 CJK 作为 ruby 基文。
fn split_trailing_cjk(out: &mut String) -> String {
    let mut idx = out.len();
    for (bi, ch) in out.char_indices().rev() {
        if is_cjk(ch) {
            idx = bi;
        } else {
            break;
        }
    }
    if idx == out.len() {
        return String::new();
    }
    let base = out[idx..].to_string();
    out.truncate(idx);
    base
}

/// 把 `汉字(hànzì)` 形态的注音转换为 `<ruby>汉字<rt>hànzì</rt></ruby>`。
pub fn render_ruby(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '(' {
            if let Some(close) = chars[i + 1..].iter().position(|&c| c == ')') {
                let close_idx = i + 1 + close;
                let reading: String = chars[i + 1..close_idx].iter().collect();
                if !reading.is_empty() {
                    let base = split_trailing_cjk(&mut out);
                    if !base.is_empty() {
                        out.push_str(&format!(
                            "<ruby>{}<rt>{}</rt></ruby>",
                            base,
                            escape_html(&reading)
                        ));
                        i = close_idx + 1;
                        continue;
                    }
                }
            }
        }
        let mut buf = [0u8; 4];
        out.push_str(&escape_html(chars[i].encode_utf8(&mut buf)));
        i += 1;
    }
    out
}

pub(crate) struct BilingualSpanLocale<'a> {
    pub language: &'a str,
    pub direction: &'static str,
}

const HANGING_VERSE_MAX_ROWS: usize = 24;

fn eligible_hanging_verse(block: &Block) -> bool {
    if block.kind != BlockKind::Verse || block.translation.is_some() {
        return false;
    }
    let count = block.text.lines().take(HANGING_VERSE_MAX_ROWS + 1).count();
    (3..=HANGING_VERSE_MAX_ROWS).contains(&count)
        && block.text.lines().all(|line| !line.trim().is_empty())
        && block.text.lines().any(|line| line.trim().chars().take(11).count() >= 11)
}

pub(crate) fn has_hanging_verse(book: &Book) -> bool {
    book.chapters.iter().any(|chapter| chapter.blocks.iter().any(eligible_hanging_verse))
}

fn hanging_verse(block: &Block, resolve: &mut impl FnMut(&str) -> String) -> Option<String> {
    if !eligible_hanging_verse(block) {
        return None;
    }
    let lines = block.text.lines().map(|row| format!(
        "<span class=\"abf-authored-verse-line\">{}</span>", resolve(&escape_html(row.trim()))
    )).collect::<Vec<_>>().join("<br/>");
    Some(format!("<p class=\"abf-verse abf-verse-hanging\">{lines}</p>"))
}

pub(crate) const HANGING_VERSE_CSS: &str = r#"
@supports (text-indent:-1em) {
  .abf-candidate-centered-gate > .abf-verse-hanging { text-align:start; }
  .abf-candidate-centered-gate > .abf-verse-hanging > .abf-authored-verse-line { display:block; padding-inline-start:1.2em; text-indent:-1.2em; overflow-wrap:anywhere; }
  .abf-candidate-centered-gate > .abf-verse-hanging > br { display:none; }
}
"#;

fn inline_content(
    block: &Block, class: &BlockClass, resolve: &mut impl FnMut(&str) -> String,
    locale: Option<&BilingualSpanLocale<'_>>,
) -> String {
    let base = match class {
        BlockClass::Ruby => render_ruby(&block.text),
        _ => escape_html(&block.text),
    };
    let base = resolve(&base);
    if let Some(tr) = &block.translation {
        if let Some(locale) = locale {
            let lang = escape_html(locale.language);
            return format!(
                "{base}<span class=\"abf-translation\" lang=\"{lang}\" xml:lang=\"{lang}\" dir=\"{}\">{}</span>",
                locale.direction, escape_html(tr),
            );
        }
        return format!("{base}<span class=\"abf-translation\">{}</span>", escape_html(tr));
    }
    base
}

/// 单块 → HTML 片段（脚注锚点使用章节 0 命名空间；整书渲染请用 [`render_chapters`]）。
pub fn block_to_html(block: &Block, settings: &LayoutSettings) -> String {
    block_to_html_in(block, settings, 0)
}

/// 单块 → HTML 片段（指定章节索引以保证脚注 id 唯一）。
pub fn block_to_html_in(block: &Block, settings: &LayoutSettings, chapter_index: usize) -> String {
    block_with_notes(block, settings, &mut |escaped| substitute_noterefs(escaped, chapter_index))
}

fn block_with_notes(block: &Block, settings: &LayoutSettings, resolve: &mut impl FnMut(&str) -> String) -> String {
    block_with_notes_and_locale(block, settings, resolve, None)
}

fn block_with_notes_and_locale(
    block: &Block, settings: &LayoutSettings, resolve: &mut impl FnMut(&str) -> String,
    locale: Option<&BilingualSpanLocale<'_>>,
) -> String {
    let class = classify(block, settings);
    let cls = class.css_class();
    match class {
        BlockClass::Heading { level } => {
            let l = level.clamp(1, 6);
            format!(
                "<h{l} class=\"{cls}\">{}</h{l}>",
                resolve(&escape_html(&block.text)),
                l = l,
                cls = cls
            )
        }
        BlockClass::Quote => {
            format!("<blockquote class=\"{cls}\">{}</blockquote>", inline_content(block, &class, resolve, locale))
        }
        BlockClass::Separator => {
            format!("<p class=\"{cls}\">{}</p>", escape_html(&block.text))
        }
        BlockClass::Special => {
            format!("<div class=\"{cls}\">{}</div>", escape_html(&block.text))
        }
        BlockClass::Verse => {
            // 诗行按行渲染：`<br/>` 比 white-space 在各阅读器中兼容性更好。
            let lines: Vec<String> = block
                .text
                .lines()
                .map(|l| resolve(&escape_html(l.trim())))
                .collect();
            format!("<p class=\"{cls}\">{}</p>", lines.join("<br/>"))
        }
        BlockClass::Dialogue => {
            format!("<p class=\"{cls}\">{}</p>", inline_content(block, &class, resolve, locale))
        }
        BlockClass::StageDirection => {
            format!("<p class=\"{cls}\">{}</p>", inline_content(block, &class, resolve, locale))
        }
        BlockClass::Exercise => {
            format!("<div class=\"{cls}\">{}</div>", inline_content(block, &class, resolve, locale))
        }
        BlockClass::KnowledgeBox => {
            format!("<div class=\"{cls}\">{}</div>", inline_content(block, &class, resolve, locale))
        }
        BlockClass::Sidebar => {
            format!("<aside class=\"{cls}\">{}</aside>", inline_content(block, &class, resolve, locale))
        }
        BlockClass::Ruby => {
            format!("<p class=\"{cls}\">{}</p>", inline_content(block, &class, resolve, locale))
        }
        BlockClass::Paragraph => {
            format!("<p class=\"{cls}\">{}</p>", inline_content(block, &class, resolve, locale))
        }
    }
}

/// 已渲染的章节文档。
#[derive(Debug, Clone)]
pub struct RenderedDoc {
    /// 相对 OEBPS 的路径（如 `text/chapter-000.xhtml`）。
    pub path: String,
    /// 章节标题（供目录）。
    pub title: String,
    /// 完整 XHTML 内容。
    pub content: String,
    /// 是否列入目录（扉页 / 版权页等辅助页为 `false`）。
    pub in_toc: bool,
}

pub(crate) fn chapter_doc_path(index: usize) -> String { format!("text/chapter-{index:03}.xhtml") }

/// EPUB 内容文档外壳（XHTML）。
pub(crate) fn xhtml_document(title: &str, body_class: &str, lang: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{lang}\" lang=\"{lang}\">\n\
<head>\n  <meta charset=\"utf-8\"/>\n  <title>{t}</title>\n  <link rel=\"stylesheet\" type=\"text/css\" href=\"../style.css\"/>\n</head>\n\
<body class=\"{bc}\">\n{b}</body>\n</html>\n",
        lang = escape_html(lang),
        t = escape_html(title),
        bc = escape_html(body_class),
        b = body
    )
}

fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.trim().is_empty())
}

/// 扉页 HTML 片段（书名 / 副标题 / 作者）；EPUB 扉页文档与打印 HTML 共用。
pub fn title_page_fragment(book: &Book) -> String {
    let m = &book.meta;
    let mut out = format!("<h1 class=\"abf-title-page\">{}</h1>\n", escape_html(&m.title));
    if let Some(s) = non_empty(&m.subtitle) {
        out.push_str(&format!(
            "<p class=\"abf-title-page-subtitle\">{}</p>\n",
            escape_html(s)
        ));
    }
    if let Some(a) = non_empty(&m.author) {
        out.push_str(&format!(
            "<p class=\"abf-title-page-author\">{}</p>\n",
            escape_html(a)
        ));
    }
    out
}

/// 扉页文档（正文前，不列入目录）。
pub fn render_title_page(book: &Book, body_class: &str, lang: &str) -> RenderedDoc {
    RenderedDoc {
        path: "text/titlepage.xhtml".to_string(),
        title: "扉页".to_string(),
        content: xhtml_document("扉页", body_class, lang, &title_page_fragment(book)),
        in_toc: false,
    }
}

fn chapter_title(book: &Book, index: usize) -> String {
    let ch = &book.chapters[index];
    ch.blocks
        .iter()
        .find_map(|b| match b.kind {
            BlockKind::Heading { .. } => Some(b.text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| ch.title.clone())
}

pub(crate) fn render_chapter_fragment(
    chapter: &abf_ir::Chapter,
    settings: &LayoutSettings,
    index: usize,
) -> String {
    let (mut body, notes) = chapter_parts(chapter, settings, index, AnnotationPlacement::ChapterNotes, false, BlockAnchors::None, None, None, None, None, None, None, None, false);
    append_chapter_notes(&mut body, &notes);
    body
}

/// 渲染所有章节为独立 XHTML 文档（EPUB 用）。注释块聚合为章末脚注区。
pub fn render_chapters(
    book: &Book,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
) -> Vec<RenderedDoc> {
    render_chapters_with_annotations(book, settings, body_class, lang, AnnotationPlacement::ChapterNotes)
}

/// Generate chapter XHTML and, when requested and present, a separate book endnotes document.
pub fn render_chapters_with_annotations(
    book: &Book,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
    placement: AnnotationPlacement,
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, lang, placement, BlockAnchors::None, None, None, None, false, None, None, None)
}

#[derive(Clone, Copy)]
enum BlockAnchors {
    None,
    Media,
    Sections,
}

pub(crate) fn render_chapters_with_sections(
    book: &Book, settings: &LayoutSettings, body_class: &str, lang: &str,
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, lang, AnnotationPlacement::ChapterNotes,
        BlockAnchors::Sections, None, None, None, false, None, None, None)
}

pub(crate) fn render_chapters_with_media_anchors(
    book: &Book,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, lang, AnnotationPlacement::ChapterNotes, BlockAnchors::Media, None, None, None, false, None, None, None)
}

pub(crate) fn render_editorial_chapters(
    book: &Book, settings: &LayoutSettings, body_class: &str, lang: &str,
    plan: &crate::editorial::EditorialPlan<'_>,
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, lang, AnnotationPlacement::ChapterNotes, BlockAnchors::None, Some(plan), None, None, false, None, None, None)
}

pub(crate) fn render_illustrated_chapters(
    book: &Book, settings: &LayoutSettings, body_class: &str, lang: &str,
    plan: &crate::editorial::EditorialPlan<'_>, figures: &crate::editorial_figures::PreparedFigures<'_>,
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, lang, AnnotationPlacement::ChapterNotes, BlockAnchors::None, Some(plan), Some(figures), None, false, None, None, None)
}

pub(crate) fn render_candidate_chapters(
    book: &Book, settings: &LayoutSettings, body_class: &str, lang: &str,
    candidate: &crate::premium_candidate::Candidate,
    figures: Option<&crate::editorial_figures::PreparedFigures<'_>>,
    placement: AnnotationPlacement,
    whole_book: bool,
) -> Vec<RenderedDoc> {
    render_candidate_chapters_with_openers(book, settings, body_class, lang, candidate, figures, placement, whole_book, None)
}

pub(crate) fn render_candidate_chapters_with_openers(
    book: &Book, settings: &LayoutSettings, body_class: &str, lang: &str,
    candidate: &crate::premium_candidate::Candidate,
    figures: Option<&crate::editorial_figures::PreparedFigures<'_>>,
    placement: AnnotationPlacement,
    whole_book: bool,
    openers: Option<&chapter_openers::PreparedChapterOpeners<'_>>,
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, lang, placement, BlockAnchors::None, None, figures, Some(candidate), whole_book, openers, None, None)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_classical_chapters(
    book: &Book, settings: &LayoutSettings, body_class: &str, lang: &str,
    candidate: &crate::premium_candidate::Candidate,
    figures: Option<&crate::editorial_figures::PreparedFigures<'_>>,
    placement: AnnotationPlacement,
    openers: Option<&chapter_openers::PreparedChapterOpeners<'_>>,
    classical: &[Option<abf_layout::classical_plan::ResolvedClassicalChapter>],
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, lang, placement, BlockAnchors::None, None, figures, Some(candidate), true, openers, Some(classical), None)
}

fn travel_neighbors(book: &Book, index: usize, signed: &[bool], lang: &str) -> String {
    if !signed.get(index).copied().unwrap_or(false) {
        return String::new();
    }
    let zh = lang.eq_ignore_ascii_case("zh") || lang.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("zh-"));
    let (label, previous, next) = if zh { ("相邻停点", "上一站", "下一站") } else { ("Adjacent route stops", "Previous stop", "Next stop") };
    let mut items = String::new();
    for (neighbor, rel, direction) in [(index.checked_sub(1), "prev", previous), (index.checked_add(1), "next", next)] {
        let Some(neighbor) = neighbor.filter(|&i| signed.get(i).copied().unwrap_or(false)) else { continue; };
        let path = chapter_doc_path(neighbor);
        let Some(sibling) = path.strip_prefix("text/") else { continue; };
        items.push_str(&format!(
            "<li><a rel=\"{rel}\" href=\"{}#bodymatter\">{}：{}</a></li>\n",
            escape_html(sibling), escape_html(direction), escape_html(&chapter_title(book, neighbor)),
        ));
    }
    if items.is_empty() { String::new() }
    else { format!("<nav class=\"abf-travel-neighbors\" aria-label=\"{label}\"><ul>\n{items}</ul></nav>\n") }
}

pub(crate) const ANSWER_BOOKLET_CSS: &str = r#"
.abf-answer-booklet { box-sizing:border-box; max-width:32em; margin-inline:auto; }
.abf-answer-booklet .abf-answer-opening { margin-block:.9em 1.7em; padding-block-end:.8em; border-block-end:2px solid currentColor; }
.abf-answer-booklet .abf-answer-opening > h1 { margin:0; font-size:1.9em; line-height:1.25; text-indent:0; overflow-wrap:anywhere; break-after:avoid; }
.abf-answer-booklet .abf-answer-list { margin:0; padding:0; list-style:none; }
.abf-answer-booklet .abf-answer-entry { margin:0 0 1.05em; padding:.75em 0 0; border-block-start:1px solid currentColor; text-indent:0; overflow-wrap:anywhere; break-inside:auto; }
.abf-answer-booklet .abf-answer-entry:first-child { padding-block-start:0; border-block-start:0; }
.abf-answer-booklet .abf-answer-entry > * { box-sizing:border-box; margin:0; padding:0; border:0; background:none; max-width:none; text-align:start; text-indent:0; line-height:1.65; white-space:pre-line; overflow-wrap:anywhere; break-inside:auto; }
"#;

// This receives only the audience-filtered, separately validated AnswerBooklet
// projection. The visible title is the same authored title already in the TOC.
pub(crate) fn render_answer_booklet_chapters(
    book: &Book, settings: &LayoutSettings, body_class: &str, lang: &str,
) -> Vec<RenderedDoc> {
    book.chapters.iter().enumerate().map(|(index, chapter)| {
        let title = &chapter.title;
        let mut body = format!(
            "<main id=\"bodymatter\" epub:type=\"bodymatter\">
<section epub:type=\"chapter\" class=\"abf-chapter abf-answer-booklet\">
<header class=\"abf-answer-opening\"><h1>{}</h1></header>
<ul class=\"abf-answer-list\">
",
            escape_html(title)
        );
        for block in &chapter.blocks {
            // No definitions can survive the answer-only audience filter. Keep
            // any authored unresolved marker literal; never manufacture a link.
            let entry = block_with_notes(block, settings, &mut |text| text.to_owned());
            body.push_str("<li class=\"abf-answer-entry\">");
            body.push_str(&entry);
            body.push_str("</li>
");
        }
        body.push_str("</ul>
</section>
</main>
");
        RenderedDoc {
            path: chapter_doc_path(index),
            title: title.clone(),
            content: xhtml_document(title, body_class, lang, &body),
            in_toc: true,
        }
    }).collect()
}

pub(crate) fn render_chapters_with_bilingual_locale(
    book: &Book, settings: &LayoutSettings, body_class: &str, source_language: &str,
    locale: &BilingualSpanLocale<'_>,
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, source_language, AnnotationPlacement::ChapterNotes,
        BlockAnchors::None, None, None, None, false, None, None, Some(locale))
}

fn render_chapters_internal(
    book: &Book,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
    placement: AnnotationPlacement,
    anchors: BlockAnchors,
    editorial: Option<&crate::editorial::EditorialPlan<'_>>,
    figures: Option<&crate::editorial_figures::PreparedFigures<'_>>,
    candidate: Option<&crate::premium_candidate::Candidate>,
    whole_book: bool,
    openers: Option<&chapter_openers::PreparedChapterOpeners<'_>>,
    classical: Option<&[Option<abf_layout::classical_plan::ResolvedClassicalChapter>]>,
    locale: Option<&BilingualSpanLocale<'_>>,
) -> Vec<RenderedDoc> {
    let mut docs = Vec::with_capacity(book.chapters.len());
    let mut notes_all = String::new();
    let end = placement == AnnotationPlacement::BookEndnotes;
    let english_endnotes = end && lang.split('-').next().is_some_and(|primary| primary.eq_ignore_ascii_case("en"));
    let gallery = if whole_book && candidate.is_some_and(|plan| plan.gallery_index()) {
        gallery_index::GalleryIndex::new(figures, openers)
    } else { None };
    let signed_stops = candidate.filter(|plan| whole_book && plan.travel_itinerary()).map(|plan| {
        book.chapters.iter().map(|chapter| plan.travel_signature(chapter)).collect::<Vec<_>>()
    });
    for (i, ch) in book.chapters.iter().enumerate() {
        let title = chapter_title(book, i);
        let chapter_role = classical.and_then(|slots| slots.get(i)).copied().flatten();
        let (mut body, notes) = chapter_parts(ch, settings, i, placement, end, anchors, editorial, figures, candidate, openers, chapter_role, gallery.as_ref().map(|index| (index, lang)), locale, english_endnotes);
        if end { append_book_notes(&mut notes_all, ch, &notes); }
        else { append_chapter_notes(&mut body, &notes); }
        if let Some(signed) = &signed_stops { body.push_str(&travel_neighbors(book, i, signed, lang)); }
        let opening = if let Some(candidate) = candidate { candidate.open_section_with_classical(whole_book, chapter_role.map(|role| role.opening)) } else { editorial.map_or_else(|| "<section class=\"abf-chapter\">\n".into(), |plan| if figures.is_some() { plan.section(ch, true) } else { plan.opening(ch) }) };
        let content = xhtml_document(
            &title,
            body_class,
            lang,
            &format!("<main id=\"bodymatter\" epub:type=\"bodymatter\">\n{opening}{body}</section>\n</main>\n"),
        );
        docs.push(RenderedDoc {
            path: chapter_doc_path(i),
            title,
            content,
            in_toc: true,
        });
    }
    if !notes_all.is_empty() {
        let title = if english_endnotes { ENGLISH_ENDNOTES_TITLE } else { "全书尾注" };
        docs.push(RenderedDoc {
            path: "text/endnotes.xhtml".into(),
            title: title.into(),
            content: xhtml_document(title, body_class, lang, &book_notes_fragment(&notes_all, english_endnotes)),
            in_toc: true,
        });
    }
    docs
}

/// 生成单文件打印 HTML（内联样式，供浏览器 print-to-pdf），不含扉页。
pub fn render_print_html(
    book: &Book,
    css: &str,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
) -> String {
    render_print_html_with(book, css, settings, body_class, lang, false)
}

/// 生成单文件打印 HTML；`title_page` 为真时在正文前加扉页。
pub fn render_print_html_with(
    book: &Book,
    css: &str,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
    title_page: bool,
) -> String {
    render_print_html_with_annotations(book, css, settings, body_class, lang, title_page, AnnotationPlacement::ChapterNotes)
}

/// Single-file print HTML with local anchors for either placement.
pub fn render_print_html_with_annotations(
    book: &Book,
    css: &str,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
    title_page: bool,
    placement: AnnotationPlacement,
) -> String {
    render_print_body(book, css, settings, body_class, lang, title_page, placement, None)
}

pub(crate) fn render_print_editorial(
    book: &Book, css: &str, settings: &LayoutSettings, body_class: &str, lang: &str,
    plan: &crate::editorial::EditorialPlan<'_>,
) -> String {
    render_print_body(book, css, settings, body_class, lang, false, AnnotationPlacement::ChapterNotes, Some(plan))
}

#[allow(clippy::too_many_arguments)]
fn render_print_body(
    book: &Book, css: &str, settings: &LayoutSettings, body_class: &str, lang: &str,
    title_page: bool, placement: AnnotationPlacement,
    editorial: Option<&crate::editorial::EditorialPlan<'_>>,
) -> String {
    let mut body = String::new();
    let mut notes_all = String::new();
    if title_page {
        body.push_str(&title_page_fragment(book));
    }
    for (i, ch) in book.chapters.iter().enumerate() {
        if let Some(plan) = editorial { body.push_str(&plan.opening(ch)); }
        else { body.push_str("<section class=\"abf-chapter\">\n"); }
        let (chapter, notes) = chapter_parts(ch, settings, i, placement, false, BlockAnchors::None, editorial, None, None, None, None, None, None, false);
        body.push_str(&chapter);
        if placement == AnnotationPlacement::BookEndnotes { append_book_notes(&mut notes_all, ch, &notes); }
        else { append_chapter_notes(&mut body, &notes); }
        body.push_str("</section>\n");
    }
    if !notes_all.is_empty() {
        body.push_str(&book_notes_fragment(&notes_all, false));
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>{t}</title>\n<style>\n{css}\n</style>\n</head>\n<body class=\"{bc}\">\n{b}</body>\n</html>\n",
        lang = escape_html(lang),
        t = escape_html(&book.meta.title),
        css = css,
        bc = escape_html(body_class),
        b = body
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travel_neighbors_use_only_immediate_source_signed_chapters() {
        let mut book = Book::new(abf_ir::BookMeta::default());
        for (index, title) in ["甲站", "乙站", "杂记", "丁站"].into_iter().enumerate() {
            let mut ch = abf_ir::Chapter::new(format!("route{index}"), title);
            ch.push(Block::heading(1, title).with_span(abf_ir::Span::new(0, 6)));
            if index == 2 { ch.push(Block::paragraph("没有提供途程签名。")); }
            ch.push(Block::sidebar("【旁注】途程：作者记录的停点。").with_span(abf_ir::Span::new(7, 30)));
            book.push(ch);
        }
        let candidate = crate::premium_candidate::Candidate::new("travel-itinerary", true).unwrap();
        let signed = book.chapters.iter().map(|ch| candidate.travel_signature(ch)).collect::<Vec<_>>();
        assert_eq!(signed, [true, true, false, true]);
        let first = travel_neighbors(&book, 0, &signed, "zh-CN");
        assert!(first.contains("rel=\"next\" href=\"chapter-001.xhtml#bodymatter\">下一站：乙站"));
        let second = travel_neighbors(&book, 1, &signed, "zh-CN");
        assert!(second.contains("rel=\"prev\" href=\"chapter-000.xhtml#bodymatter\">上一站：甲站"));
        assert!(!second.contains("rel=\"next\""));
        assert!(travel_neighbors(&book, 2, &signed, "zh-CN").is_empty());
        assert!(travel_neighbors(&book, 3, &signed, "zh-CN").is_empty());
        book.chapters[0].blocks[0].span = None;
        assert!(!candidate.travel_signature(&book.chapters[0]));
    }

    use abf_ir::{Chapter, Block};

    fn sample() -> Book {
        let mut b = Book::new(abf_ir::BookMeta {
            title: "测试".into(),
            author: None,
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let mut ch = Chapter::new("ch0", "第一章");
        ch.blocks = vec![
            Block::heading(2, "第一章"),
            Block::paragraph("正文 & <内容>。"),
            Block::paragraph("汉字(hànzì)"),
            Block::paragraph("* * *"),
        ];
        b.push(ch);
        b
    }

    #[test]
    fn escape_works() {
        assert_eq!(escape_html("a<b>&\"'"), "a&lt;b&gt;&amp;&quot;&#39;");
    }

    #[test]
    fn blocks_render_expected_tags() {
        let s = LayoutSettings::default();
        let html = block_to_html(&Block::heading(2, "第一章"), &s);
        assert!(html.contains("<h2"));
        assert!(html.contains("第一章"));

        let html = block_to_html(&Block::paragraph("a<b"), &s);
        assert!(html.contains("&lt;b"));
        assert!(html.contains("class=\"abf-paragraph\""));
    }

    #[test]
    fn ruby_conversion() {
        assert_eq!(
            render_ruby("汉字(hànzì)之美"),
            "<ruby>汉字<rt>hànzì</rt></ruby>之美"
        );
    }

    #[test]
    fn note_placement_keeps_explicit_ids_repeats_and_two_chapters_separate() {
        let mut book = sample();
        book.chapters[0].push(Block::paragraph("引用[^1]、再引用[^1]。缺失[^8]。"));
        book.chapters[0].push(Block::paragraph("[^1]: 甲注。"));
        let mut second = Chapter::new("second", "第二章");
        second.push(Block::paragraph("也引用[^1]"));
        second.push(Block::paragraph("[^1] 乙注。"));
        book.push(second);
        let settings = &LayoutSettings::default();
        let chapter = render_chapters(&book, settings, "abf", "zh-CN");
        assert!(!chapter.iter().any(|d| d.path.contains("endnotes")));
        assert!(chapter[0].content.contains("href=\"#fn-ch0-1\"") && chapter[0].content.contains("id=\"fn-ch0-1\""));
        assert!(chapter[0].content.contains("id=\"ref-ch0-1-2\""));
        assert!(chapter[0].content.contains("href=\"#ref-ch0-1-2\""));
        assert!(chapter[0].content.contains("缺失[^8]"));
        let end = render_chapters_with_annotations(&book, settings, "abf", "zh-CN", AnnotationPlacement::BookEndnotes);
        assert!(end[0].content.contains("href=\"endnotes.xhtml#fn-ch0-1\""));
        assert!(!end[0].content.contains("甲注"));
        let notes = &end.last().unwrap().content;
        assert!(notes.contains("epub:type=\"endnotes\""));
        assert!(notes.contains("id=\"fn-ch1-1\"") && notes.contains("乙注。"));
        assert!(notes.contains("href=\"chapter-000.xhtml#ref-ch0-1-2\""));
        let print = render_print_html_with_annotations(&book, "", settings, "abf", "zh-CN", false, AnnotationPlacement::BookEndnotes);
        assert!(print.contains("href=\"#ref-ch0-1-2\"") && print.contains("href=\"#fn-ch1-1\""));
        assert!(!print.contains(".xhtml#"));
    }

    #[test]
    fn chapters_render_full_xhtml() {
        let docs = render_chapters(&sample(), &LayoutSettings::default(), "abf-cjk", "zh-CN");
        assert_eq!(docs.len(), 1);
        assert!(docs[0].content.contains("<html"));
        assert!(docs[0].content.contains("<section class=\"abf-chapter\">"));
        assert_eq!(docs[0].path, "text/chapter-000.xhtml");
        assert_eq!(docs[0].title, "第一章");
    }

    #[test]
    fn print_html_inlines_css() {
        let html = render_print_html(&sample(), "p{orphans:2;}", &LayoutSettings::default(), "abf-cjk", "zh-CN");
        assert!(html.contains("<style>"));
        assert!(html.contains("orphans:2;"));
        assert!(html.contains("abf-chapter"));
    }

    #[test]
    fn hanging_verse_keeps_literal_short_stanzas_and_note_resolution() {
        let mut calls = 0;
        let mut resolve = |text: &str| { calls += 1; text.to_owned() };
        let short = Block::verse(["Frost", "Tide", "Clear", "Home"]);
        assert!(hanging_verse(&short, &mut resolve).is_none());
        let longer = Block::verse(["One long line continues.[^1]", "Just a line", "<bright> & still"]);
        let markup = hanging_verse(&longer, &mut resolve).unwrap();
        assert_eq!(calls, 3);
        assert_eq!(markup.matches("<br/>").count(), 2);
        assert_eq!(markup.matches("abf-authored-verse-line").count(), 3);
        assert!(markup.contains("continues.[^1]") && markup.contains("&lt;bright&gt; &amp; still"));
        assert!(!markup.contains("<a "));
    }

    #[test]
    fn verse_renders_one_line_per_break() {
        let b = Block::verse(["白日依山尽，", "黄河入海流。"]);
        let html = block_to_html(&b, &LayoutSettings::default());
        assert_eq!(html, "<p class=\"abf-verse\">白日依山尽，<br/>黄河入海流。</p>");
    }

    #[test]
    fn title_page_is_opt_in() {
        let doc = render_title_page(&sample(), "abf-cjk", "zh-CN");
        assert_eq!(doc.path, "text/titlepage.xhtml");
        assert!(!doc.in_toc);
        assert!(doc.content.contains("<h1 class=\"abf-title-page\">测试</h1>"));
        let print = render_print_html_with(&sample(), "", &LayoutSettings::default(), "abf-cjk", "zh-CN", true);
        assert!(print.contains("abf-title-page"));
        let plain = render_print_html(&sample(), "", &LayoutSettings::default(), "abf-cjk", "zh-CN");
        assert!(!plain.contains("abf-title-page"));
    }
}

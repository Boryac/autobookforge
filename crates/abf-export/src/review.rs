//! 审阅交付包：生成自包含单页 HTML，供作者 / 责编 / 外部审稿人离线查阅
//! 修改对比与批注（PRD #30）。

use std::io;
use std::path::Path;

use abf_ir::{BlockKind, Book};
use serde::{Deserialize, Serialize};

use crate::html::escape_html;

pub const MAX_REVIEW_HTML_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct ReviewPackageReceipt {
    pub schema_version: u8,
    pub bytes: usize,
    pub blake3: String,
    pub source_revision: String,
    pub chapters: usize,
    pub notes: usize,
    pub publication_approved: bool,
}

/// Export approved local source as a fresh (never replaced) self-contained
/// package. The caller selects an ordinary output path in an approved parent.
/// Receipt identifies the exact resulting bytes, not a signature or approval.
pub fn write_review_package(
    book: &Book,
    notes: &[ReviewNote],
    lang: &str,
    destination: &Path,
) -> io::Result<ReviewPackageReceipt> {
    write_review_package_with_ranges(book, notes, &[], lang, destination)
}

/// Export with optional, note-order byte ranges relative to the noted block.
pub fn write_review_package_with_ranges(
    book: &Book,
    notes: &[ReviewNote],
    ranges: &[Option<ReviewRange>],
    lang: &str,
    destination: &Path,
) -> io::Result<ReviewPackageReceipt> {
    prepare_review_package(book, notes, ranges, lang, None)?.write_to(destination)
}

/// A rendered review artifact and its byte receipt, before any file operation.
pub struct PreparedReviewPackage {
    html: String,
    receipt: ReviewPackageReceipt,
}

impl PreparedReviewPackage {
    pub fn as_bytes(&self) -> &[u8] {
        self.html.as_bytes()
    }

    pub fn receipt(&self) -> &ReviewPackageReceipt {
        &self.receipt
    }

    pub fn write_to(self, destination: &Path) -> io::Result<ReviewPackageReceipt> {
        crate::interactive::publish_html(destination, self.as_bytes())?;
        Ok(self.receipt)
    }
}

/// Bind a local review edition to caller-provided exact input/options evidence.
/// The binding is a lowercase BLAKE3 digest, not a signature or authorization.
pub fn prepare_bound_review_package(
    book: &Book,
    notes: &[ReviewNote],
    ranges: &[Option<ReviewRange>],
    lang: &str,
    input_binding: &str,
) -> io::Result<PreparedReviewPackage> {
    if input_binding.len() != 64
        || !input_binding
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid review input binding",
        ));
    }
    prepare_review_package(book, notes, ranges, lang, Some(input_binding))
}

fn prepare_review_package(
    book: &Book,
    notes: &[ReviewNote],
    ranges: &[Option<ReviewRange>],
    lang: &str,
    binding: Option<&str>,
) -> io::Result<PreparedReviewPackage> {
    let mut html = render_review_package_with_ranges(book, notes, ranges, lang);
    if let Some(binding) = binding {
        const HEAD: &str = "<meta charset=\"utf-8\"/>\n";
        // Always present in our generated, static document template.
        let insert = html
            .find(HEAD)
            .expect("review template has a charset header")
            + HEAD.len();
        html.insert_str(
            insert,
            &format!("<meta name=\"abf-review-input-binding\" content=\"{binding}\"/>\n"),
        );
    }
    if html.len() > MAX_REVIEW_HTML_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "review package exceeds 64 MiB",
        ));
    }
    let receipt = ReviewPackageReceipt {
        schema_version: 1,
        bytes: html.len(),
        blake3: blake3::hash(html.as_bytes()).to_hex().to_string(),
        source_revision: review_source_revision(book),
        chapters: book.chapters.len(),
        notes: notes.len(),
        publication_approved: false,
    };
    Ok(PreparedReviewPackage { html, receipt })
}

/// 一条审阅批注（映射到章节 / 块坐标）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewNote {
    pub chapter_index: usize,
    pub block_index: usize,
    /// 原文片段。
    pub original: String,
    /// 建议替换；`None` 表示删除。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
    /// 修改理由。
    #[serde(default)]
    pub reason: String,
    /// 层级（L1–L4）。
    #[serde(default)]
    pub level: String,
}

/// Half-open UTF-8 byte range relative to a review note's original block.
#[derive(Clone, Copy, Debug)]
pub struct ReviewRange {
    pub start: usize,
    pub end: usize,
}

/// Stable content revision for comparing an offline review package with its source.
/// Input includes displayed book metadata, chapter IDs/order, block kinds and text,
/// and bilingual text. Source byte offsets are intentionally excluded. This is a
/// comparison ID, not a signature or proof of authorship.
pub fn review_source_revision(book: &Book) -> String {
    fn frame(hasher: &mut blake3::Hasher, text: &str) {
        hasher.update(&(text.len() as u64).to_le_bytes());
        hasher.update(text.as_bytes());
    }
    fn optional_frame(hasher: &mut blake3::Hasher, text: Option<&str>) {
        hasher.update(&[u8::from(text.is_some())]);
        if let Some(text) = text {
            frame(hasher, text);
        }
    }

    let mut hasher = blake3::Hasher::new();
    hasher.update(b"autobookforge-review-source-v1\0");
    frame(&mut hasher, &book.meta.title);
    optional_frame(&mut hasher, book.meta.author.as_deref());
    optional_frame(&mut hasher, book.meta.language.as_deref());
    hasher.update(&(book.chapters.len() as u64).to_le_bytes());
    for chapter in &book.chapters {
        frame(&mut hasher, &chapter.id);
        frame(&mut hasher, &chapter.title);
        hasher.update(&(chapter.blocks.len() as u64).to_le_bytes());
        for block in &chapter.blocks {
            use BlockKind::*;
            match block.kind {
                Heading { level } => hasher.update(&[0, level]),
                Paragraph => hasher.update(&[1]),
                Quote => hasher.update(&[2]),
                Separator => hasher.update(&[3]),
                Verse => hasher.update(&[4]),
                Dialogue => hasher.update(&[5]),
                StageDirection => hasher.update(&[6]),
                Exercise => hasher.update(&[7]),
                KnowledgeBox => hasher.update(&[8]),
                Sidebar => hasher.update(&[9]),
            };
            frame(&mut hasher, &block.text);
            optional_frame(&mut hasher, block.translation.as_deref());
        }
    }
    format!("abf-review-v1:{}", hasher.finalize().to_hex())
}

/// 生成审阅交付包 HTML（自包含，无外部资源）。
pub fn render_review_package(book: &Book, notes: &[ReviewNote], lang: &str) -> String {
    render_review_package_with_ranges(book, notes, &[], lang)
}

fn markup_block(
    text: &str,
    notes: &[(usize, &ReviewNote)],
    ranges: &[Option<ReviewRange>],
) -> String {
    let html = |text: &str| escape_html(text).replace('\n', "<br/>");
    let mut candidates: Vec<ReviewRange> = notes
        .iter()
        .filter_map(|(i, note)| {
            let range = ranges.get(*i).copied().flatten()?;
            if range.start >= range.end
                || text.get(range.start..range.end)? != note.original.as_str()
            {
                return None;
            }
            Some(range)
        })
        .collect();
    candidates.sort_unstable_by_key(|range| (range.start, range.end));

    let mut rendered = String::new();
    let mut cursor = 0;
    let mut first = 0;
    // Suppress the entirety of every intersecting cluster, not just the
    // later candidate. Adjacent non-overlapping ranges remain independent.
    while first < candidates.len() {
        let range = candidates[first];
        let mut limit = range.end;
        let mut next = first + 1;
        while next < candidates.len() && candidates[next].start < limit {
            limit = limit.max(candidates[next].end);
            next += 1;
        }
        if next == first + 1 {
            rendered.push_str(&html(&text[cursor..range.start]));
            rendered.push_str("<mark>");
            rendered.push_str(&html(&text[range.start..range.end]));
            rendered.push_str("</mark>");
            cursor = range.end;
        }
        first = next;
    }
    rendered.push_str(&html(&text[cursor..]));
    rendered
}

fn render_review_package_with_ranges(
    book: &Book,
    notes: &[ReviewNote],
    ranges: &[Option<ReviewRange>],
    lang: &str,
) -> String {
    let ranges = if ranges.len() == notes.len() {
        ranges
    } else {
        &[]
    };
    let title = escape_html(&book.meta.title);
    let author = book.meta.author.as_deref().unwrap_or("");
    let total_notes = notes.len();
    let source_revision = review_source_revision(book);

    // 按章节汇总批注数。
    let mut per_chapter =
        vec![std::collections::BTreeMap::<usize, Vec<_>>::new(); book.chapters.len()];
    for (i, n) in notes.iter().enumerate() {
        if book
            .chapters
            .get(n.chapter_index)
            .and_then(|ch| ch.blocks.get(n.block_index))
            .is_some()
        {
            per_chapter[n.chapter_index]
                .entry(n.block_index)
                .or_default()
                .push((i, n));
        }
    }

    // 批注总览。
    let mut summary = String::new();
    if notes.is_empty() {
        summary.push_str("<p class=\"empty\">本稿暂无修改批注。</p>\n");
    } else {
        summary.push_str("<ol class=\"note-list\">\n");
        for (i, n) in notes.iter().enumerate() {
            let ch_title = book
                .chapters
                .get(n.chapter_index)
                .map(|c| c.title.as_str())
                .unwrap_or("?");
            let repl = match &n.replacement {
                Some(r) if !r.is_empty() => format!("<ins>{}</ins>", escape_html(r)),
                _ => "<span class=\"del\">（删除）</span>".to_string(),
            };
            let ordinal = i + 1;
            let location = format!(
                "{} · 第 {} 块",
                escape_html(ch_title),
                n.block_index.saturating_add(1)
            );
            let target = if book
                .chapters
                .get(n.chapter_index)
                .and_then(|ch| ch.blocks.get(n.block_index))
                .is_some()
            {
                format!(
                    "<a class=\"where\" id=\"review-summary-{ordinal}\" href=\"#review-note-{ordinal}\">批注 {ordinal}：{location}</a>"
                )
            } else {
                format!("<span class=\"where\">{location}</span>")
            };
            summary.push_str(&format!(
                "<li>{target} <del>{}</del> → {} <span class=\"reason\">{}</span></li>\n",
                escape_html(&n.original),
                repl,
                escape_html(&n.reason)
            ));
        }
        summary.push_str("</ol>\n");
    }

    // 正文 + 行内批注。
    let mut body = String::new();
    for (ci, ch) in book.chapters.iter().enumerate() {
        body.push_str(&format!(
            "<section class=\"chapter\"><h2>{} <span class=\"ch-notes\">{} 条批注</span></h2>\n",
            escape_html(&ch.title),
            per_chapter[ci].values().map(Vec::len).sum::<usize>()
        ));
        for (bi, block) in ch.blocks.iter().enumerate() {
            let cls = match block.kind {
                BlockKind::Heading { .. } => "block heading",
                BlockKind::Quote => "block quote",
                BlockKind::Separator => "block separator",
                BlockKind::Verse => "block verse",
                _ => "block",
            };
            let block_notes = per_chapter[ci].get(&bi).map_or(&[][..], Vec::as_slice);
            let text = markup_block(&block.text, block_notes, ranges);
            body.push_str(&format!("<p class=\"{cls}\">{text}</p>\n"));
            for (i, n) in block_notes {
                let ordinal = i + 1;
                let repl = match &n.replacement {
                    Some(r) if !r.is_empty() => format!("<ins>{}</ins>", escape_html(r)),
                    _ => "<span class=\"del\">（删除）</span>".to_string(),
                };
                body.push_str(&format!(
                    "<aside class=\"note\" id=\"review-note-{ordinal}\" tabindex=\"-1\" aria-label=\"批注 {ordinal}\"><span class=\"tag\">{}</span> <del>{}</del> → {} <div class=\"reason\">{}</div><a href=\"#review-summary-{ordinal}\">返回批注 {ordinal} 总览</a></aside>\n",
                    escape_html(if n.level.is_empty() { "批注" } else { &n.level }),
                    escape_html(&n.original),
                    repl,
                    escape_html(&n.reason)
                ));
            }
        }
        body.push_str("</section>\n");
    }

    format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\"/>\n<meta name=\"abf-review-source-revision\" content=\"{source_revision}\"/>\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\"/>\n<title>审阅交付包 · {title}</title>\n<style>\n\
body{{font-family:\"Noto Serif SC\",\"Source Han Serif SC\",serif;max-width:760px;margin:0 auto;padding:32px 24px;color:#1f2328;line-height:1.8;}}\n\
header{{border-bottom:2px solid #F04438;padding-bottom:16px;margin-bottom:24px;}}\n\
header h1{{margin:0 0 4px;font-size:26px;}}\n\
.meta{{color:#6b7280;font-size:13px;}}\n\
.stats{{display:flex;gap:18px;margin-top:12px;font-size:13px;}}\n\
.stats b{{font-size:20px;color:#F04438;}}\n\
h2{{font-size:20px;margin:32px 0 12px;border-left:4px solid #F04438;padding-left:10px;}}\n\
.ch-notes{{font-size:12px;color:#9ca3af;font-weight:normal;margin-left:8px;}}\n\
.block{{margin:0 0 12px;text-indent:2em;}}\n\
.block.heading{{text-indent:0;font-weight:bold;font-size:18px;}}\n\
.block.quote{{margin-left:2em;color:#6b7280;font-style:italic;}}\n\
.block.separator{{text-align:center;color:#9ca3af;text-indent:0;}}\n\
.block.verse{{text-indent:0;text-align:center;line-height:2;}}\n\
aside.note{{margin:8px 0 16px;padding:10px 14px;border-left:3px solid #F04438;background:#fff5f4;font-size:13.5px;}}\n\
.tag{{display:inline-block;font-size:11px;font-weight:bold;color:#fff;background:#F04438;border-radius:4px;padding:1px 6px;margin-right:6px;}}\n\
del{{color:#b42318;text-decoration:line-through;}}\n\
ins{{color:#067647;text-decoration:none;font-weight:bold;}}\n\
.del{{color:#b42318;}}\n\
.reason{{color:#6b7280;font-size:12px;margin-top:2px;}}\n\
.note-list{{font-size:13.5px;}}\n\
.note-list li{{margin-bottom:6px;}}\n\
.where{{color:#374151;font-size:13px;margin-right:4px;}}\n\
a:focus-visible,aside.note:target{{outline:2px solid #355386;outline-offset:3px;}}\n\
mark{{background:#ffe8ad;color:#241600;}}\n\
.empty{{color:#9ca3af;}}\n\
footer code{{overflow-wrap:anywhere;}}\n\
footer{{margin-top:40px;padding-top:12px;border-top:1px solid #e5e7eb;color:#9ca3af;font-size:12px;}}\n\
</style>\n</head>\n<body>\n\
<header>\n  <h1>{title}</h1>\n  <div class=\"meta\">审阅交付包 · Review Package{author_part}</div>\n  <div class=\"stats\"><span><b>{chapters}</b> 章</span><span><b>{total_notes}</b> 条批注</span></div>\n</header>\n\
<section class=\"summary\"><h2>批注总览</h2>\n{summary}</section>\n\
{body}\n\
<footer>由 AutoBookForge 生成 · 审阅交付包（自包含 HTML，可离线打开）<div>书稿版本标识：<code>{source_revision}</code></div></footer>\n</body>\n</html>\n",
        lang = escape_html(lang),
        title = title,
        author_part = if author.trim().is_empty() {
            String::new()
        } else {
            format!(" · 作者：{}", escape_html(author))
        },
        chapters = book.chapters.len(),
        total_notes = total_notes,
        summary = summary,
        body = body
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn sample() -> Book {
        let mut b = Book::new(BookMeta {
            title: "审阅测试".into(),
            author: Some("作者甲".into()),
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let mut ch = Chapter::new("c0", "第一章");
        ch.blocks = vec![
            Block::heading(2, "第一章"),
            Block::paragraph("他迫不急待地出发了。"),
        ];
        b.push(ch);
        b
    }

    #[test]
    fn review_package_is_self_contained_with_annotations() {
        let book = sample();
        let notes = vec![ReviewNote {
            chapter_index: 0,
            block_index: 1,
            original: "迫不急待".into(),
            replacement: Some("迫不及待".into()),
            reason: "成语错字".into(),
            level: "L2".into(),
        }];
        let html = render_review_package(&book, &notes, "zh-CN");
        assert!(html.contains("审阅交付包"));
        assert!(html.contains("<del>迫不急待</del>"));
        assert!(html.contains("<ins>迫不及待</ins>"));
        assert!(html.contains("成语错字"));
        assert!(html.contains("1 条批注"));
        assert!(
            !html.contains("http://") && !html.contains("https://"),
            "应自包含无外链"
        );
    }

    #[test]
    fn package_embeds_a_deterministic_source_revision_and_detects_content_changes() {
        let book = sample();
        let revision = review_source_revision(&book);
        let first = render_review_package(&book, &[], "zh-CN");
        assert!(first.contains(&format!(
            r#"<meta name="abf-review-source-revision" content="{revision}"/>"#
        )));
        assert!(first.contains(&format!("<code>{revision}</code>")));
        assert!(first.contains("default-src 'none'; style-src 'unsafe-inline'"));
        assert_eq!(first, render_review_package(&book.clone(), &[], "zh-CN"));
        assert!(render_review_package(&book, &[], "en").contains(&revision));

        let mut changed = book.clone();
        changed.chapters[0].blocks[1].text.push('！');
        let changed_revision = review_source_revision(&changed);
        assert_ne!(changed_revision, revision);
        assert!(render_review_package(&changed, &[], "zh-CN").contains(&changed_revision));
        changed = book.clone();
        changed.chapters[0].blocks.swap(0, 1);
        assert_ne!(review_source_revision(&changed), revision);

        changed = book.clone();
        changed.chapters[0].blocks[1].span = Some(abf_ir::Span::new(3, 6));
        assert_eq!(review_source_revision(&changed), revision);
    }

    #[test]
    fn explicit_byte_ranges_highlight_only_the_exact_repetition_and_ignore_conflicts() {
        let mut book = sample();
        let text = "甲、迫不急待；乙、迫不急待<&";
        book.chapters[0].blocks[1].text = text.into();
        let first = text.find("迫不急待").unwrap();
        let second = text.rfind("迫不急待").unwrap();
        let pair = "迫不急待".len();
        let note = ReviewNote {
            chapter_index: 0,
            block_index: 1,
            original: "迫不急待".into(),
            replacement: Some("迫不及待".into()),
            reason: "<img src=bogus>".into(),
            level: "L2".into(),
        };
        let range = |start, end| Some(ReviewRange { start, end });
        let html = render_review_package_with_ranges(
            &book,
            std::slice::from_ref(&note),
            &[range(second, second + pair)],
            "zh-CN",
        );
        assert!(html.contains("甲、迫不急待；乙、<mark>迫不急待</mark>&lt;&amp;"));
        assert!(html.contains("id=\"review-summary-1\" href=\"#review-note-1\""));
        assert!(html.contains("id=\"review-note-1\" tabindex=\"-1\""));
        assert!(html.contains("href=\"#review-summary-1\""));
        assert!(html.contains("&lt;img src=bogus&gt;"));
        assert!(!html.contains("<img"));
        let wrong_range = range(first + 1, first + pair);
        let wrong = render_review_package_with_ranges(
            &book,
            std::slice::from_ref(&note),
            &[wrong_range],
            "zh-CN",
        );
        assert!(!wrong.contains("<mark>"));
        assert!(wrong.contains("id=\"review-note-1\""));
        let conflict = render_review_package_with_ranges(
            &book,
            &[note.clone(), note],
            &[range(first, first + pair), range(first, first + pair)],
            "zh-CN",
        );
        assert!(!conflict.contains("<mark>"));
        assert!(conflict.contains("href=\"#review-summary-2\""));
    }

    #[test]
    fn empty_notes_render_placeholder() {
        let html = render_review_package(&sample(), &[], "zh-CN");
        assert!(html.contains("本稿暂无修改批注"));
    }
}

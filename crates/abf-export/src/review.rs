//! 审阅交付包：生成自包含单页 HTML，供作者 / 责编 / 外部审稿人离线查阅
//! 修改对比与批注（PRD #30）。

use abf_ir::{BlockKind, Book};
use serde::{Deserialize, Serialize};

use crate::html::escape_html;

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

/// 生成审阅交付包 HTML（自包含，无外部资源）。
pub fn render_review_package(book: &Book, notes: &[ReviewNote], lang: &str) -> String {
    let title = escape_html(&book.meta.title);
    let author = book.meta.author.as_deref().unwrap_or("");
    let total_notes = notes.len();

    // 按章节汇总批注数。
    let mut per_chapter: Vec<Vec<&ReviewNote>> = vec![Vec::new(); book.chapters.len()];
    for n in notes {
        if let Some(slot) = per_chapter.get_mut(n.chapter_index) {
            slot.push(n);
        }
    }

    // 批注总览。
    let mut summary = String::new();
    if notes.is_empty() {
        summary.push_str("<p class=\"empty\">本稿暂无修改批注。</p>\n");
    } else {
        summary.push_str("<ol class=\"note-list\">\n");
        for n in notes {
            let ch_title = book
                .chapters
                .get(n.chapter_index)
                .map(|c| c.title.as_str())
                .unwrap_or("?");
            let repl = match &n.replacement {
                Some(r) if !r.is_empty() => format!("<ins>{}</ins>", escape_html(r)),
                _ => "<span class=\"del\">（删除）</span>".to_string(),
            };
            summary.push_str(&format!(
                "<li><span class=\"where\">{} · 第 {} 块</span> <del>{}</del> → {} <span class=\"reason\">{}</span></li>\n",
                escape_html(ch_title),
                n.block_index + 1,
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
            per_chapter[ci].len()
        ));
        for (bi, block) in ch.blocks.iter().enumerate() {
            let cls = match block.kind {
                BlockKind::Heading { .. } => "block heading",
                BlockKind::Quote => "block quote",
                BlockKind::Separator => "block separator",
                BlockKind::Verse => "block verse",
                _ => "block",
            };
            let text = escape_html(&block.text).replace('\n', "<br/>");
            body.push_str(&format!("<p class=\"{cls}\">{text}</p>\n"));
            for n in per_chapter[ci].iter().filter(|n| n.block_index == bi) {
                let repl = match &n.replacement {
                    Some(r) if !r.is_empty() => format!("<ins>{}</ins>", escape_html(r)),
                    _ => "<span class=\"del\">（删除）</span>".to_string(),
                };
                body.push_str(&format!(
                    "<aside class=\"note\"><span class=\"tag\">{}</span> <del>{}</del> → {} <div class=\"reason\">{}</div></aside>\n",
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
        "<!DOCTYPE html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>审阅交付包 · {title}</title>\n<style>\n\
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
.where{{color:#9ca3af;font-size:12px;margin-right:4px;}}\n\
.empty{{color:#9ca3af;}}\n\
footer{{margin-top:40px;padding-top:12px;border-top:1px solid #e5e7eb;color:#9ca3af;font-size:12px;}}\n\
</style>\n</head>\n<body>\n\
<header>\n  <h1>{title}</h1>\n  <div class=\"meta\">审阅交付包 · Review Package{author_part}</div>\n  <div class=\"stats\"><span><b>{chapters}</b> 章</span><span><b>{total_notes}</b> 条批注</span></div>\n</header>\n\
<section class=\"summary\"><h2>批注总览</h2>\n{summary}</section>\n\
{body}\n\
<footer>由 AutoBookForge 生成 · 审阅交付包（自包含 HTML，可离线打开）</footer>\n</body>\n</html>\n",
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
        ch.blocks = vec![Block::heading(2, "第一章"), Block::paragraph("他迫不急待地出发了。")];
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
        assert!(!html.contains("http://") && !html.contains("https://"), "应自包含无外链");
    }

    #[test]
    fn empty_notes_render_placeholder() {
        let html = render_review_package(&sample(), &[], "zh-CN");
        assert!(html.contains("本稿暂无修改批注"));
    }
}

//! Book IR → XHTML 渲染（EPUB 章节文档与打印 HTML 共用）。

use abf_ir::{Block, BlockKind, Book};
use abf_layout::{classify, BlockClass, LayoutSettings};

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

fn inline_content(block: &Block, class: &BlockClass) -> String {
    match class {
        BlockClass::Ruby => render_ruby(&block.text),
        _ => escape_html(&block.text),
    }
}

/// 单块 → HTML 片段。
pub fn block_to_html(block: &Block, settings: &LayoutSettings) -> String {
    let class = classify(block, settings);
    let cls = class.css_class();
    match class {
        BlockClass::Heading { level } => {
            let l = level.clamp(1, 6);
            format!(
                "<h{l} class=\"{cls}\">{}</h{l}>",
                escape_html(&block.text),
                l = l,
                cls = cls
            )
        }
        BlockClass::Quote => {
            format!("<blockquote class=\"{cls}\">{}</blockquote>", inline_content(block, &class))
        }
        BlockClass::Separator => {
            format!("<p class=\"{cls}\">{}</p>", escape_html(&block.text))
        }
        BlockClass::Special => {
            format!("<div class=\"{cls}\">{}</div>", escape_html(&block.text))
        }
        BlockClass::Ruby => {
            format!("<p class=\"{cls}\">{}</p>", render_ruby(&block.text))
        }
        BlockClass::Paragraph => {
            format!("<p class=\"{cls}\">{}</p>", escape_html(&block.text))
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

/// 渲染所有章节为独立 XHTML 文档（EPUB 用）。
pub fn render_chapters(
    book: &Book,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
) -> Vec<RenderedDoc> {
    render_chapters_internal(book, settings, body_class, lang, false)
}

pub(crate) fn render_chapters_internal(
    book: &Book, settings: &LayoutSettings, body_class: &str, lang: &str, sections: bool,
) -> Vec<RenderedDoc> {
    let mut docs = Vec::with_capacity(book.chapters.len());
    for (i, ch) in book.chapters.iter().enumerate() {
        let title = chapter_title(book, i);
        let mut body = String::new();
        for (block_index, block) in ch.blocks.iter().enumerate() {
            let mut html = block_to_html(block, settings);
            if sections && matches!(block.kind, BlockKind::Heading { level: 2 | 3 }) {
                // Preflight admits only real H2/H3 blocks, which render as h2/h3.
                let id = crate::epub_sections::fragment(i, block_index);
                html.insert_str(3, &format!(" id=\"{id}\""));
            }
            body.push_str(&html);
            body.push('\n');
        }
        let content = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\" lang=\"{lang}\">\n\
<head>\n  <meta charset=\"utf-8\"/>\n  <title>{t}</title>\n  <link rel=\"stylesheet\" type=\"text/css\" href=\"../style.css\"/>\n</head>\n\
<body class=\"{bc}\">\n<section class=\"abf-chapter\">\n{b}</section>\n</body>\n</html>\n",
            lang = escape_html(lang),
            t = escape_html(&title),
            bc = escape_html(body_class),
            b = body
        );
        docs.push(RenderedDoc {
            path: format!("text/chapter-{i:03}.xhtml"),
            title,
            content,
        });
    }
    docs
}

/// 生成单文件打印 HTML（内联样式，供浏览器 print-to-pdf）。
pub fn render_print_html(
    book: &Book,
    css: &str,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
) -> String {
    let mut body = String::new();
    for ch in &book.chapters {
        body.push_str("<section class=\"abf-chapter\">\n");
        for block in &ch.blocks {
            body.push_str(&block_to_html(block, settings));
            body.push('\n');
        }
        body.push_str("</section>\n");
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
    use abf_ir::{Chapter, Block};

    fn sample() -> Book {
        let mut b = Book::new(abf_ir::BookMeta {
            title: "测试".into(),
            author: None,
            language: Some("zh-CN".into()),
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
}

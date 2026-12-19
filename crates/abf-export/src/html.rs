//! Book IR → XHTML 渲染（EPUB 章节文档与打印 HTML 共用）。

use std::sync::OnceLock;

use abf_ir::{Block, BlockKind, Book};
use abf_layout::{classify, BlockClass, LayoutSettings};
use regex::Regex;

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

fn noteref_re() -> &'static Regex {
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
            let n: u32 = caps[1].parse().unwrap_or(0);
            let rest = text[caps.get(0).unwrap().end()..].trim_start();
            return (Some(n), rest);
        }
    }
    for prefix in ["注：", "注:"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            return (None, rest.trim_start());
        }
    }
    (None, text)
}

/// 注释脚手架：章内脚注号分配与锚点渲染。
struct FootnoteCollector {
    chapter_index: usize,
    used: std::collections::BTreeSet<u32>,
    items: Vec<(u32, String)>,
}

impl FootnoteCollector {
    fn new(chapter_index: usize) -> Self {
        Self {
            chapter_index,
            used: std::collections::BTreeSet::new(),
            items: Vec::new(),
        }
    }

    fn note_used_inline(&mut self, text: &str) {
        for caps in noteref_re().captures_iter(text) {
            if let Ok(n) = caps[1].parse::<u32>() {
                self.used.insert(n);
            }
        }
    }

    fn push(&mut self, explicit: Option<u32>, body: &str) {
        let n = match explicit {
            Some(n) if !self.used.contains(&n) => n,
            Some(_) | None => {
                // 取未占用的最小正整数。
                let mut n = 1u32;
                while self.used.contains(&n) {
                    n += 1;
                }
                n
            }
        };
        self.used.insert(n);
        let ci = self.chapter_index;
        self.items.push((
            n,
            format!(
                "<aside class=\"abf-footnote\" epub:type=\"footnote\" id=\"fn-ch{ci}-{n}\"><span class=\"abf-footnote-num\">[{n}]</span> {}</aside>",
                substitute_noterefs(&escape_html(body), ci)
            ),
        ));
    }

    fn render(&self) -> String {
        if self.items.is_empty() {
            return String::new();
        }
        let mut out = String::from("<h3 class=\"abf-footnotes-title\">注释</h3>\n");
        for (_, html) in &self.items {
            out.push_str(html);
            out.push('\n');
        }
        out
    }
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

fn inline_content(block: &Block, class: &BlockClass, chapter_index: usize) -> String {
    let base = match class {
        BlockClass::Ruby => render_ruby(&block.text),
        _ => escape_html(&block.text),
    };
    let base = substitute_noterefs(&base, chapter_index);
    if let Some(tr) = &block.translation {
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
    let class = classify(block, settings);
    let cls = class.css_class();
    match class {
        BlockClass::Heading { level } => {
            let l = level.clamp(1, 6);
            format!(
                "<h{l} class=\"{cls}\">{}</h{l}>",
                substitute_noterefs(&escape_html(&block.text), chapter_index),
                l = l,
                cls = cls
            )
        }
        BlockClass::Quote => {
            format!("<blockquote class=\"{cls}\">{}</blockquote>", inline_content(block, &class, chapter_index))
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
                .map(|l| substitute_noterefs(&escape_html(l.trim()), chapter_index))
                .collect();
            format!("<p class=\"{cls}\">{}</p>", lines.join("<br/>"))
        }
        BlockClass::Dialogue => {
            format!("<p class=\"{cls}\">{}</p>", inline_content(block, &class, chapter_index))
        }
        BlockClass::StageDirection => {
            format!("<p class=\"{cls}\">{}</p>", inline_content(block, &class, chapter_index))
        }
        BlockClass::Exercise => {
            format!("<div class=\"{cls}\">{}</div>", inline_content(block, &class, chapter_index))
        }
        BlockClass::KnowledgeBox => {
            format!("<div class=\"{cls}\">{}</div>", inline_content(block, &class, chapter_index))
        }
        BlockClass::Sidebar => {
            format!("<aside class=\"{cls}\">{}</aside>", inline_content(block, &class, chapter_index))
        }
        BlockClass::Ruby => {
            format!("<p class=\"{cls}\">{}</p>", inline_content(block, &class, chapter_index))
        }
        BlockClass::Paragraph => {
            format!("<p class=\"{cls}\">{}</p>", inline_content(block, &class, chapter_index))
        }
    }
}

/// 一个块的「块级 HTML + 是否为注释源」：注释块（Special / `[^n]` 开头的段落）不直接进正文。
fn block_or_note(
    block: &Block,
    settings: &LayoutSettings,
    chapter_index: usize,
    notes: &mut FootnoteCollector,
) -> Option<String> {
    let (explicit, _) = parse_note(&block.text);
    let is_note = explicit.is_some() || matches!(classify(block, settings), BlockClass::Special);
    if is_note {
        let (explicit, body) = parse_note(&block.text);
        if !body.is_empty() {
            notes.push(explicit, body);
        }
        return None;
    }
    notes.note_used_inline(&block.text);
    Some(block_to_html_in(block, settings, chapter_index))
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

/// EPUB 内容文档外壳（XHTML）。
fn xhtml_document(title: &str, body_class: &str, lang: &str, body: &str) -> String {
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

/// 渲染所有章节为独立 XHTML 文档（EPUB 用）。注释块聚合为章末脚注区。
pub fn render_chapters(
    book: &Book,
    settings: &LayoutSettings,
    body_class: &str,
    lang: &str,
) -> Vec<RenderedDoc> {
    let mut docs = Vec::with_capacity(book.chapters.len());
    for (i, ch) in book.chapters.iter().enumerate() {
        let title = chapter_title(book, i);
        let mut body = String::new();
        let mut notes = FootnoteCollector::new(i);
        for block in &ch.blocks {
            if let Some(html) = block_or_note(block, settings, i, &mut notes) {
                body.push_str(&html);
                body.push('\n');
            }
        }
        body.push_str(&notes.render());
        let content = xhtml_document(
            &title,
            body_class,
            lang,
            &format!("<section class=\"abf-chapter\">\n{b}</section>\n", b = body),
        );
        docs.push(RenderedDoc {
            path: format!("text/chapter-{i:03}.xhtml"),
            title,
            content,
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
    let mut body = String::new();
    if title_page {
        body.push_str(&title_page_fragment(book));
    }
    for (i, ch) in book.chapters.iter().enumerate() {
        body.push_str("<section class=\"abf-chapter\">\n");
        let mut notes = FootnoteCollector::new(i);
        for block in &ch.blocks {
            if let Some(html) = block_or_note(block, settings, i, &mut notes) {
                body.push_str(&html);
                body.push('\n');
            }
        }
        body.push_str(&notes.render());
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

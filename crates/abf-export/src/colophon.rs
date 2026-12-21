//! 标准版权页（Colophon）：由 [`abf_ir::BookMeta`] 扩展元数据单一数据源生成。
//!
//! 仅当存在扩展元数据（出版社 / ISBN / 出版日期 / 丛书 / 版权声明）时产出；
//! 否则返回 `None`（不往书里塞空页）。

use abf_ir::Book;

use crate::html::{escape_html, RenderedDoc};

/// 生成版权页文档；无扩展元数据时返回 `None`。
pub fn render_colophon(book: &Book, lang: &str) -> Option<RenderedDoc> {
    let m = &book.meta;
    let has_any = [m.publisher.as_deref(), m.isbn.as_deref(), m.publish_date.as_deref(), m.rights.as_deref(), m.series_name.as_deref()]
        .iter()
        .any(|x| x.map(|s| !s.trim().is_empty()).unwrap_or(false));
    if !has_any {
        return None;
    }

    let mut rows = String::new();
    let mut row = |label: &str, value: &str| {
        rows.push_str(&format!(
            "    <p class=\"abf-colophon-row\"><span class=\"abf-colophon-label\">{label}</span><span>{}</span></p>\n",
            escape_html(value)
        ));
    };
    if let Some(v) = non_empty(&m.publisher) {
        row("出版社", v);
    }
    if let Some(v) = non_empty(&m.isbn) {
        row("ISBN", v);
    }
    if let Some(v) = non_empty(&m.publish_date) {
        row("出版日期", v);
    }
    if let (Some(name), Some(idx)) = (non_empty(&m.series_name), non_empty(&m.series_index)) {
        row("丛书", &format!("{name} · 第 {idx} 种"));
    } else if let Some(name) = non_empty(&m.series_name) {
        row("丛书", name);
    }

    let rights = non_empty(&m.rights)
        .map(|r| format!("    <p class=\"abf-colophon-rights\">{}</p>\n", escape_html(r)))
        .unwrap_or_default();
    let subtitle = non_empty(&m.subtitle)
        .map(|s| format!("\n    <p class=\"abf-colophon-subtitle\">{}</p>", escape_html(s)))
        .unwrap_or_default();
    let author = non_empty(&m.author)
        .map(|a| format!("\n    <p class=\"abf-colophon-author\">{}</p>", escape_html(a)))
        .unwrap_or_default();

    let content = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\" lang=\"{lang}\">\n\
<head>\n  <meta charset=\"utf-8\"/>\n  <title>版权页</title>\n  <link rel=\"stylesheet\" type=\"text/css\" href=\"../style.css\"/>\n</head>\n\
<body class=\"abf-colophon-page\">\n<section class=\"abf-colophon\">\n    <h2 class=\"abf-colophon-title\">{title}</h2>{subtitle}{author}\n{rows}{rights}    <p class=\"abf-colophon-brand\">AutoBookForge 精排</p>\n</section>\n</body>\n</html>\n",
        lang = escape_html(lang),
        title = escape_html(&m.title),
        subtitle = subtitle,
        author = author,
        rows = rows,
        rights = rights,
    );

    Some(RenderedDoc {
        path: "text/colophon.xhtml".to_string(),
        title: "版权页".to_string(),
        content,
        in_toc: false,
    })
}

fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::BookMeta;

    #[test]
    fn no_extended_meta_renders_nothing() {
        let book = Book::new(BookMeta {
            title: "书".into(),
            ..Default::default()
        });
        assert!(render_colophon(&book, "zh-CN").is_none());
    }

    #[test]
    fn renders_rows_and_series() {
        let book = Book::new(BookMeta {
            title: "山海异闻录".into(),
            author: Some("青梧".into()),
            publisher: Some("例出版社".into()),
            isbn: Some("978-7-000-000000-0".into()),
            publish_date: Some("2026-01".into()),
            series_name: Some("异闻系列".into()),
            series_index: Some("3".into()),
            rights: Some("版权所有，侵权必究".into()),
            ..Default::default()
        });
        let doc = render_colophon(&book, "zh-CN").expect("应有版权页");
        assert_eq!(doc.path, "text/colophon.xhtml");
        assert!(doc.content.contains("例出版社"));
        assert!(!doc.content.contains("urn:isbn"));
        assert!(doc.content.contains("978-7-000-000000-0"));
        assert!(doc.content.contains("异闻系列 · 第 3 种"));
        assert!(doc.content.contains("版权所有，侵权必究"));
    }
}

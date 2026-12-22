//! Explicit local-package credits for a publication. No package payload is executed or embedded.

use abf_assets::packages::{LocalPackageLibrary, PackageCredit, PackageFileKey, RightsContext};
use abf_export::html::escape_html;
use abf_ir::{Block, Book, Chapter};

use super::{BuildRequest, PipelineError};

pub(crate) struct PackageAttribution {
    pub(crate) key: String,
    credits: Vec<PackageCredit>,
}

fn xml_chars(text: &str) -> bool {
    text.chars().all(|c| matches!(c,
        '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'
    ))
}

/// Public HTTPS citation only, never fetched. Disallow query/fragment and
/// private-style hosts instead of publishing credentials or local file paths.
fn public_source(text: &str) -> bool {
    if text.len() > 2048
        || text.bytes().any(|b| {
            !b.is_ascii_graphic() || matches!(b, b'?' | b'#' | b'\\' | b'<' | b'>' | b'"' | b'\'')
        })
    {
        return false;
    }
    let Some(rest) = text.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    let Some((_, suffix)) = authority.rsplit_once('.') else {
        return false;
    };
    if suffix.len() < 2
        || !suffix.bytes().all(|b| b.is_ascii_alphabetic())
        || ["local", "internal", "localhost", "lan", "home"]
            .iter()
            .any(|s| suffix.eq_ignore_ascii_case(s))
    {
        return false;
    }
    authority.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

// The existing XHTML renderer expects prose. Neutralize the opening delimiter
// of an input looking like a manuscript footnote reference in summary text.
// The companion rights page retains exact original text, without IR transforms.
fn literal_summary(text: &str) -> String {
    text.replace("[^", "[\u{2060}^")
}

impl PackageAttribution {
    pub(crate) fn prepare(
        req: &BuildRequest,
        library: &LocalPackageLibrary,
        selected: &[PackageFileKey],
    ) -> Result<Self, PipelineError> {
        if selected.is_empty() || selected.len() > 64 || req.formats.is_empty() {
            return Err(PipelineError::Attribution(
                "select 1–64 files and at least one publication format",
            ));
        }
        let context = if req.commercial || !req.allow_noncommercial {
            RightsContext::Commercial
        } else {
            RightsContext::NonCommercial
        };
        let credits = library.credits(selected.iter().cloned(), context)?;
        for credit in &credits {
            if !public_source(&credit.source)
                || [&credit.title, &credit.creator]
                    .iter()
                    .any(|s| s.len() > 512 || !xml_chars(s) || s.contains(['\r', '\n']))
                || credit
                    .notice_text
                    .as_deref()
                    .is_some_and(|notice| !xml_chars(notice))
            {
                return Err(PipelineError::Attribution(
                    "credit fields must be safe text and a public HTTPS source without query, fragment, or credentials",
                ));
            }
        }
        let rows: Vec<_> = credits
            .iter()
            .map(|c| {
                serde_json::json!({
                    "package": c.key.package.id,
                    "revision": c.key.package.version,
                    "file": c.key.file,
                    "title": c.title,
                    "creator": c.creator,
                    "source": c.source,
                    "license": c.license.identifier(),
                    "notice": c.notice_text,
                })
            })
            .collect();
        let data = serde_json::to_vec(&serde_json::json!({
            "schema": "package-credit-v1",
            "commercial_constraints": context == RightsContext::Commercial,
            "selected": rows,
        }))
        .map_err(|e| PipelineError::Layout(e.to_string()))?;
        Ok(Self {
            key: abf_ir::content_fingerprint(&data),
            credits,
        })
    }

    pub(crate) fn append_summary(&self, book: &mut Book) {
        let mut id = "package-rights".to_owned();
        while book.chapter(&id).is_some() {
            id.push('-');
        }
        let mut page = Chapter::new(id, "素材权利说明");
        page.push(Block::heading(2, "素材权利说明"));
        page.push(Block::paragraph(
            "以下为本版选用的素材。完整许可声明请见同目录随附的 .rights.html 文件。",
        ));
        for credit in &self.credits {
            page.push(Block::paragraph(format!(
                "素材：{} · 创作者：{} · 许可：{} · 来源：{}",
                literal_summary(&credit.title),
                literal_summary(&credit.creator),
                credit.license.identifier(),
                literal_summary(&credit.source)
            )));
        }
        book.push(page);
    }

    pub(crate) fn rights_page(&self, title: &str) -> String {
        let text = |s: &str| escape_html(s).replace('\r', "&#13;");
        let mut page = format!(
            r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action 'none'"><title>素材权利说明 · {}</title><main><h1>素材权利说明</h1><p>{}</p>"#,
            text(title),
            text(title),
        );
        for c in &self.credits {
            page.push_str(&format!(
                "<section><h2>{}</h2><dl><dt>创作者</dt><dd>{}</dd><dt>来源</dt><dd>{}</dd><dt>许可证</dt><dd>{}</dd></dl>",
                text(&c.title), text(&c.creator), text(&c.source), text(c.license.identifier()),
            ));
            if let Some(url) = c.license.reference_url() {
                page.push_str(&format!("<p>许可证文本地址：{}</p>", text(url)));
            }
            if let Some(notice) = &c.notice_text {
                page.push_str(&format!(
                    "<h3>随附许可声明</h3><pre><span>{}</span></pre>",
                    text(notice)
                ));
            }
            page.push_str("</section>");
        }
        page.push_str("</main></html>\n");
        page
    }
}

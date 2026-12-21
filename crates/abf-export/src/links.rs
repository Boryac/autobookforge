//! Type-checked publisher links for digital and printable editions (PRD #31).
//! No network checks, counterpart calls, or code execution occur during construction/rendering.

use crate::escape_html;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublisherLinkKind {
    Website,
    Author,
    Purchase,
}

impl PublisherLinkKind {
    fn label(self) -> &'static str {
        match self {
            Self::Website => "官网",
            Self::Author => "作者主页",
            Self::Purchase => "购买",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublisherLink {
    kind: PublisherLinkKind,
    label: String,
    href: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PublisherLinkError {
    #[error("需要明确的链接文案")]
    MissingLabel,
    #[error("需要标准 HTTPS 链接（无账号信息、特殊端口或无效编码）")]
    InvalidDestination,
}

fn normalize_https(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() > 2048 {
        return None;
    }
    let (scheme, rest) = value.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let pos = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..pos];
    let host = authority.strip_suffix(":443").unwrap_or(authority);
    let valid_label = |label: &str| {
        !label.is_empty() && label.len() <= 63
            && !label.starts_with('-') && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if host.len() > 253
        || !host.contains('.')
        || !host.split('.').all(valid_label)
        || !host.rsplit('.').next()?.bytes().any(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let tail = &rest[pos..];
    let bytes = tail.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !(b.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=%".contains(&b)) {
            return None;
        }
        if b == b'%' {
            let encoded = std::str::from_utf8(bytes.get(i+1..i+3)?).ok()?;
            if !encoded.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
            let decoded = u8::from_str_radix(encoded, 16).ok()?;
            if decoded.is_ascii_control() || decoded == b'\\' {
                return None;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    // Only normalize scheme/hostname and omit the default HTTPS port; query/fragment bytes
    // can be semantically significant and stay unchanged.
    let slash = if tail.starts_with('/') { "" } else { "/" };
    Some(format!("https://{}{slash}{tail}", host.to_ascii_lowercase()))
}

impl PublisherLink {
    pub fn new(kind: PublisherLinkKind, label: &str, destination: &str) -> Result<Self, PublisherLinkError> {
        let label = label.trim();
        if label.is_empty() || label.chars().any(char::is_control) {
            return Err(PublisherLinkError::MissingLabel);
        }
        Ok(Self {
            kind,
            label: label.to_owned(),
            href: normalize_https(destination).ok_or(PublisherLinkError::InvalidDestination)?,
        })
    }

    pub fn href(&self) -> &str { &self.href }
    pub fn label(&self) -> &str { &self.label }

    /// Text suitable for print or plain-text export; no unsupported QR-code claim.
    pub fn plain_text(&self) -> String {
        format!("{}：{}（{}）", self.kind.label(), self.label, self.href)
    }
}

/// Render validated links as an escaped appendix (XHTML/HTML), or as printed addresses.
pub fn render_publisher_links(links: &[PublisherLink], print: bool) -> String {
    if links.is_empty() {
        return String::new();
    }
    let mut out = String::from("<section class=\"abf-publisher-links\"><h2>出版信息链接</h2><ul>\n");
    for link in links {
        if print {
            out.push_str(&format!("<li>{}</li>\n", escape_html(&link.plain_text())));
        } else {
            out.push_str(&format!(
                "<li>{}：<a href=\"{}\" rel=\"external noreferrer\">{}</a></li>\n",
                link.kind.label(), escape_html(link.href()), escape_html(link.label())
            ));
        }
    }
    out.push_str("</ul></section>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_escapes_publisher_provided_link() {
        let l = PublisherLink::new(PublisherLinkKind::Author, "作者 <主页>", " HTTPS://Books.Example:443?x=%E4%B8%AD&y=1#author ").unwrap();
        assert_eq!(l.href(), "https://books.example/?x=%E4%B8%AD&y=1#author");
        assert!(render_publisher_links(std::slice::from_ref(&l), false).contains(r#"<a href="https://books.example/?x=%E4%B8%AD&amp;y=1#author" rel="external noreferrer">作者 &lt;主页&gt;</a>"#));
        let print = render_publisher_links(&[l], true);
        assert!(print.contains("https://books.example/"));
        assert!(!print.contains("<a "));
    }

    #[test]
    fn rejects_ambiguous_or_executable_destinations() {
        for destination in [
            "javascript:alert(1)", "//book.example", "http://book.example",
            "https://safe.example@elsewhere.example/path", "https://book.example:8888",
            "https://book.example\\elsewhere.example", "https://book.example/%0A",
            "https://book.example/%", "https://book.example/<", "https://book.example/\x00",
            "https://book..example", "https://127.0.0.1",
        ] {
            assert_eq!(PublisherLink::new(PublisherLinkKind::Purchase, "购买", destination), Err(PublisherLinkError::InvalidDestination), "{destination:?}");
        }
        assert_eq!(PublisherLink::new(PublisherLinkKind::Website, " ", "https://book.example"), Err(PublisherLinkError::MissingLabel));
    }
}

//! 学术引用（PRD #04 子集）：BibTeX 解析、GB/T 7714 风格参考文献格式化与
//! 正文 `[@key]` 引用标记替换（按首次出现顺序编号，书末追加「参考文献」章）。
//!
//! 纯函数、无网络、无额外依赖；覆盖 article / book / inproceedings / thesis /
//! techreport / misc 等常见条目类型。

use abf_ir::{Block, Book, Chapter};

/// 一条 BibTeX 文献条目。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BibEntry {
    pub key: String,
    pub entry_type: String,
    pub author: Option<String>,
    pub title: Option<String>,
    pub journal: Option<String>,
    pub booktitle: Option<String>,
    pub year: Option<String>,
    pub publisher: Option<String>,
    pub volume: Option<String>,
    pub number: Option<String>,
    pub pages: Option<String>,
    pub doi: Option<String>,
    pub url: Option<String>,
}

impl BibEntry {
    fn field(&self, name: &str) -> Option<&str> {
        let v = match name {
            "author" => self.author.as_deref(),
            "title" => self.title.as_deref(),
            "journal" => self.journal.as_deref(),
            "booktitle" => self.booktitle.as_deref(),
            "year" => self.year.as_deref(),
            "publisher" => self.publisher.as_deref(),
            "volume" => self.volume.as_deref(),
            "number" => self.number.as_deref(),
            "pages" => self.pages.as_deref(),
            "doi" => self.doi.as_deref(),
            "url" => self.url.as_deref(),
            _ => None,
        };
        v.map(str::trim).filter(|s| !s.is_empty())
    }
}

/// 解析 BibTeX 文本为条目列表（忽略 `@comment` / `@preamble` / `@string`）。
pub fn parse_bibtex(src: &str) -> Vec<BibEntry> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'@' {
            i += 1;
            continue;
        }
        i += 1;
        // 条目类型
        let t_start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
            i += 1;
        }
        let entry_type = src[t_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'{' && bytes[i] != b'(') {
            continue;
        }
        let open = bytes[i];
        let close = if open == b'{' { b'}' } else { b')' };
        i += 1;
        if matches!(entry_type.as_str(), "comment" | "preamble" | "string") {
            // 跳过整个块
            let mut depth = 1i32;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == open {
                    depth += 1;
                } else if bytes[i] == close {
                    depth -= 1;
                }
                i += 1;
            }
            continue;
        }
        // key 到第一个逗号
        let k_start = i;
        while i < bytes.len() && bytes[i] != b',' && bytes[i] != close {
            i += 1;
        }
        let key = src[k_start..i].trim().to_string();
        if i < bytes.len() && bytes[i] == b',' {
            i += 1;
        }
        let mut entry = BibEntry {
            key,
            entry_type,
            ..Default::default()
        };
        // 字段循环
        loop {
            while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] == close {
                if i < bytes.len() {
                    i += 1;
                }
                break;
            }
            let f_start = i;
            while i < bytes.len() && bytes[i] != b'=' && bytes[i] != close && bytes[i] != b',' {
                i += 1;
            }
            let field = src[f_start..i].trim().to_ascii_lowercase();
            if i >= bytes.len() || bytes[i] != b'=' {
                // 无法解析，跳到块尾
                let mut depth = 1i32;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == open {
                        depth += 1;
                    } else if bytes[i] == close {
                        depth -= 1;
                    }
                    i += 1;
                }
                break;
            }
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let value: String;
            if bytes[i] == b'{' || bytes[i] == b'"' {
                let q = bytes[i];
                let end_q = if q == b'{' { b'}' } else { b'"' };
                i += 1;
                let v_start = i;
                let mut depth = 1i32;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == q {
                        depth += 1;
                    } else if bytes[i] == end_q {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    i += 1;
                }
                value = src[v_start..i].replace(['{', '}'], "");
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let v_start = i;
                while i < bytes.len() && bytes[i] != b',' && bytes[i] != close {
                    i += 1;
                }
                value = src[v_start..i].trim().to_string();
            }
            match field.as_str() {
                "author" => entry.author = Some(value),
                "title" => entry.title = Some(value),
                "journal" => entry.journal = Some(value),
                "booktitle" => entry.booktitle = Some(value),
                "year" => entry.year = Some(value),
                "publisher" => entry.publisher = Some(value),
                "volume" => entry.volume = Some(value),
                "number" => entry.number = Some(value),
                "pages" => entry.pages = Some(value),
                "doi" => entry.doi = Some(value),
                "url" => entry.url = Some(value),
                _ => {}
            }
        }
        if !entry.key.is_empty() {
            out.push(entry);
        }
    }
    out
}

fn type_marker(entry_type: &str) -> &'static str {
    match entry_type {
        "article" => "J",
        "book" | "inbook" => "M",
        "inproceedings" | "conference" | "proceedings" => "C",
        "phdthesis" | "mastersthesis" | "thesis" => "D",
        "techreport" | "report" => "R",
        "online" | "misc" | "webpage" => "EB/OL",
        _ => "Z",
    }
}

/// GB/T 7714 风格参考文献文本（确定性、无外部样式表）。
pub fn format_reference(e: &BibEntry) -> String {
    let author = e
        .field("author")
        .map(|a| a.replace(" and ", ", "))
        .unwrap_or_else(|| "佚名".to_string());
    let title = e.field("title").unwrap_or("（无题名）");
    let marker = type_marker(&e.entry_type);
    let year = e.field("year");
    let pages = e.field("pages").map(|p| p.replace("--", "-"));
    let mut s = format!("{author}. {title}[{marker}]");
    match e.entry_type.as_str() {
        "article" => {
            s.push_str(". ");
            if let Some(j) = e.field("journal") {
                s.push_str(j);
                s.push_str(", ");
            }
            if let Some(y) = year {
                s.push_str(y);
            }
            if let Some(v) = e.field("volume") {
                s.push_str(", ");
                s.push_str(v);
                if let Some(n) = e.field("number") {
                    s.push('(');
                    s.push_str(n);
                    s.push(')');
                }
            } else if let Some(n) = e.field("number") {
                s.push_str(", (");
                s.push_str(n);
                s.push(')');
            }
            if let Some(p) = &pages {
                s.push_str(": ");
                s.push_str(p);
            }
            s.push('.');
        }
        "book" | "inbook" => {
            s.push_str(". ");
            if let Some(p) = e.field("publisher") {
                s.push_str(p);
                s.push_str(", ");
            }
            if let Some(y) = year {
                s.push_str(y);
            }
            s.push('.');
        }
        "inproceedings" | "conference" | "proceedings" => {
            s.push_str("//");
            if let Some(b) = e.field("booktitle") {
                s.push_str(b);
                s.push_str(". ");
            }
            if let Some(y) = year {
                s.push_str(y);
            }
            if let Some(p) = &pages {
                s.push_str(": ");
                s.push_str(p);
            }
            s.push('.');
        }
        _ => {
            s.push_str(". ");
            if let Some(y) = year {
                s.push_str(y);
            }
            if let Some(p) = e.field("publisher") {
                s.push_str(", ");
                s.push_str(p);
            }
            s.push('.');
        }
    }
    if let Some(doi) = e.field("doi") {
        s.push_str(&format!(" DOI: {doi}."));
    } else if let Some(url) = e.field("url") {
        s.push_str(&format!(" {url}."));
    }
    s
}

/// 引用替换结果。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CitationReport {
    /// 按首次出现顺序编号的引用键。
    pub cited: Vec<String>,
    /// 正文中出现但 BibTeX 里没有的键。
    pub missing: Vec<String>,
    /// 替换的引用标记数。
    pub replaced: usize,
}

/// 解析 `[@a]` 或 `[@a; @b]` 片段为键列表；不是引用标记时返回 `None`。
fn parse_citation(inner: &str) -> Option<Vec<String>> {
    let parts: Vec<&str> = inner.split(';').map(str::trim).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let mut keys = Vec::new();
    for p in parts {
        let k = p.strip_prefix('@')?.trim();
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '-')) {
            return None;
        }
        keys.push(k.to_string());
    }
    Some(keys)
}

/// 替换文本中的引用标记：`[@key]` → `[n]`；多键 `[@a; @b]` → `[1,2]`。
fn replace_citations_in_text(
    text: &str,
    entries: &[BibEntry],
    cited: &mut Vec<String>,
    missing: &mut Vec<String>,
    replaced: &mut usize,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("[@") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        if let Some(end) = after.find(']') {
            let inner = &after[1..end]; // 不含 '[' 与 ']'
            if let Some(keys) = parse_citation(inner) {
                let mut nums: Vec<String> = Vec::new();
                for k in keys {
                    if entries.iter().any(|e| e.key == k) {
                        let idx = match cited.iter().position(|c| c == &k) {
                            Some(i) => i,
                            None => {
                                cited.push(k.clone());
                                cited.len() - 1
                            }
                        };
                        nums.push((idx + 1).to_string());
                    } else {
                        if !missing.contains(&k) {
                            missing.push(k.clone());
                        }
                        nums.push(format!("?{}", k));
                    }
                }
                out.push('[');
                out.push_str(&nums.join(","));
                out.push(']');
                *replaced += 1;
                rest = &after[end + 1..];
                continue;
            }
        }
        // 不是合法引用：原样保留 "[@"，继续向后扫描
        out.push_str("[@");
        rest = &after[2..];
    }
    out.push_str(rest);
    out
}

/// 把正文中的 `[@key]` 替换为编号引用，并在书末追加「参考文献」章节。
pub fn apply_citations(book: &mut Book, entries: &[BibEntry]) -> CitationReport {
    let mut report = CitationReport::default();
    for ch in &mut book.chapters {
        for block in &mut ch.blocks {
            if block.text.contains("[@") {
                block.text = replace_citations_in_text(
                    &block.text,
                    entries,
                    &mut report.cited,
                    &mut report.missing,
                    &mut report.replaced,
                );
            }
        }
    }
    if !report.cited.is_empty() {
        let mut chapter = Chapter::new("references", "参考文献");
        chapter.push(Block::heading(2, "参考文献"));
        for (i, key) in report.cited.iter().enumerate() {
            if let Some(e) = entries.iter().find(|e| &e.key == key) {
                chapter.push(Block::paragraph(format!("[{}] {}", i + 1, format_reference(e))));
            }
        }
        book.push(chapter);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{BookMeta, Chapter};

    const BIB: &str = r#"
@article{knuth1984,
  author = {Donald E. Knuth and others},
  title = {Literate Programming},
  journal = {The Computer Journal},
  year = {1984},
  volume = {27},
  number = {2},
  pages = {97--111},
}

@book{lamport1994,
  author = {Leslie Lamport},
  title = {LaTeX: A Document Preparation System},
  publisher = {Addison-Wesley},
  year = {1994},
}

@comment{ignored entry}
"#;

    #[test]
    fn parses_bibtex_entries() {
        let entries = parse_bibtex(BIB);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].key, "knuth1984");
        assert_eq!(entries[0].entry_type, "article");
        assert_eq!(entries[0].title.as_deref(), Some("Literate Programming"));
        assert_eq!(entries[0].pages.as_deref(), Some("97--111"));
        assert_eq!(entries[1].key, "lamport1994");
        assert_eq!(entries[1].publisher.as_deref(), Some("Addison-Wesley"));
    }

    #[test]
    fn formats_gbt7714_style() {
        let entries = parse_bibtex(BIB);
        let a = format_reference(&entries[0]);
        assert!(a.starts_with("Donald E. Knuth, others. Literate Programming[J]. The Computer Journal, 1984, 27(2): 97-111."), "{a}");
        let b = format_reference(&entries[1]);
        assert_eq!(b, "Leslie Lamport. LaTeX: A Document Preparation System[M]. Addison-Wesley, 1994.");
    }

    #[test]
    fn applies_citations_and_appends_references() {
        let mut book = Book::new(BookMeta {
            title: "论文".into(),
            ..Default::default()
        });
        let mut ch = Chapter::new("c0", "引言");
        ch.push(Block::paragraph("方法见 [@knuth1984]。另见 [@lamport1994; @knuth1984]。缺失 [@nobody]。"));
        book.push(ch);
        let entries = parse_bibtex(BIB);
        let report = apply_citations(&mut book, &entries);
        assert_eq!(report.replaced, 3);
        assert_eq!(report.cited, vec!["knuth1984", "lamport1994"]);
        assert_eq!(report.missing, vec!["nobody"]);
        assert_eq!(book.chapters[0].blocks[0].text, "方法见 [1]。另见 [2,1]。缺失 [?nobody]。");
        assert_eq!(book.chapters.len(), 2);
        let refs = &book.chapters[1];
        assert_eq!(refs.title, "参考文献");
        assert!(refs.blocks[1].text.starts_with("[1] Donald E. Knuth"));
        assert!(refs.blocks[2].text.starts_with("[2] Leslie Lamport"));
    }

    #[test]
    fn non_citation_brackets_are_untouched() {
        let mut book = Book::new(BookMeta::default());
        let mut ch = Chapter::new("c0", "x");
        ch.push(Block::paragraph("普通[方括号]与 [@] 都不应被改写。"));
        book.push(ch);
        let report = apply_citations(&mut book, &[]);
        assert_eq!(report.replaced, 0);
        assert_eq!(book.chapters.len(), 1);
        assert_eq!(book.chapters[0].blocks[0].text, "普通[方括号]与 [@] 都不应被改写。");
    }
}

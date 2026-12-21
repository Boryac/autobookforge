//! 发行渠道预设（Channel Profiles）：平台格式建议、必填元数据与合规检查。
//!
//! 离线确定性实现：不依赖任何平台 API；直连上传属云端能力，本模块负责
//! 「导出前把渠道特有元数据注入 OPF」与「按渠道规则体检书稿元数据」。

use abf_ir::Book;
use serde::{Deserialize, Serialize};

/// 内置发行渠道。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Channel {
    /// Amazon Kindle Direct Publishing。
    Kdp,
    /// Apple Books。
    AppleBooks,
    /// 微信读书。
    WechatRead,
    /// 京东读书。
    JdRead,
    /// 当当阅读。
    Dangdang,
    /// 出版社自有渠道（EPUB + PDF，元数据要求最完整）。
    Publisher,
}

impl Channel {
    /// 全部内置渠道（顺序即展示顺序）。
    pub const ALL: [Channel; 6] = [
        Channel::Kdp,
        Channel::AppleBooks,
        Channel::WechatRead,
        Channel::JdRead,
        Channel::Dangdang,
        Channel::Publisher,
    ];

    /// 标识（`[export] channel` / `--channel`）。
    pub fn id(self) -> &'static str {
        match self {
            Channel::Kdp => "kdp",
            Channel::AppleBooks => "apple-books",
            Channel::WechatRead => "wechat-read",
            Channel::JdRead => "jd-read",
            Channel::Dangdang => "dangdang",
            Channel::Publisher => "publisher",
        }
    }

    /// 由标识解析；大小写不敏感，忽略连字符与空格。
    pub fn parse(s: &str) -> Option<Channel> {
        let key: String = s
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        Self::ALL.into_iter().find(|c| c.id().replace('-', "") == key)
    }

    /// 名称（中文, English）。
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Channel::Kdp => ("Amazon KDP", "Amazon KDP"),
            Channel::AppleBooks => ("Apple Books", "Apple Books"),
            Channel::WechatRead => ("微信读书", "WeChat Read"),
            Channel::JdRead => ("京东读书", "JD Read"),
            Channel::Dangdang => ("当当阅读", "Dangdang"),
            Channel::Publisher => ("出版社渠道", "Publisher"),
        }
    }

    /// 渠道说明（中文, English）。
    pub fn blurb(self) -> (&'static str, &'static str) {
        match self {
            Channel::Kdp => ("EPUB 3 优先；需作者与简介，封面元数据兼容", "EPUB 3 preferred; author and description required"),
            Channel::AppleBooks => ("EPUB 3；不强制嵌入字体，ISBN 可选", "EPUB 3; no embedded fonts required, ISBN optional"),
            Channel::WechatRead => ("EPUB 3；中文内容需完整书名 / 作者 / 简介", "EPUB 3; Chinese titles need title, author, description"),
            Channel::JdRead => ("EPUB 3；需作者、简介与分类", "EPUB 3; needs author, description and subject"),
            Channel::Dangdang => ("EPUB 3；需出版社信息，ISBN 建议填写", "EPUB 3; publisher required, ISBN recommended"),
            Channel::Publisher => ("EPUB + PDF；ISBN / 出版社 / 版权声明齐备", "EPUB + PDF; ISBN, publisher and rights required"),
        }
    }

    /// 渠道建议的输出格式。
    pub fn formats(self) -> &'static [&'static str] {
        match self {
            Channel::Publisher => &["epub", "pdf"],
            _ => &["epub"],
        }
    }

    /// 渠道必填元数据字段（`BookMeta` 字段名）。
    pub fn required_fields(self) -> &'static [&'static str] {
        match self {
            Channel::Kdp => &["title", "author", "language", "description"],
            Channel::AppleBooks => &["title", "author", "language"],
            Channel::WechatRead => &["title", "author", "description"],
            Channel::JdRead => &["title", "author", "description", "subject"],
            Channel::Dangdang => &["title", "author", "publisher", "description"],
            Channel::Publisher => &["title", "author", "language", "isbn", "publisher", "rights"],
        }
    }

    /// 注入 EPUB OPF `<metadata>` 的渠道专属 XML 行（无则为空串）。
    pub fn opf_meta(self) -> &'static str {
        match self {
            // 兼容旧版阅读器 / KDP 的封面指针（EPUB2 meta，与 EPUB3 cover-image 并存）。
            Channel::Kdp => "    <meta name=\"cover\" content=\"cover\"/>\n",
            // Apple Books：不要求嵌入字体，避免被标记为需指定字体。
            Channel::AppleBooks => "    <meta property=\"ibooks:specified-fonts\">false</meta>\n",
            _ => "",
        }
    }
}

/// 合规问题级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IssueSeverity {
    Error,
    Warn,
    Info,
}

/// 一条渠道合规问题。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelIssue {
    pub severity: IssueSeverity,
    pub field: String,
    pub message: String,
}

fn meta_field<'a>(book: &'a Book, field: &str) -> Option<&'a str> {
    let m = &book.meta;
    let v: Option<&str> = match field {
        "title" => Some(m.title.as_str()),
        "author" => m.author.as_deref(),
        "language" => m.language.as_deref(),
        "description" => m.description.as_deref(),
        "subject" => m.subject.as_deref(),
        "publisher" => m.publisher.as_deref(),
        "isbn" => m.isbn.as_deref(),
        "rights" => m.rights.as_deref(),
        "publish_date" => m.publish_date.as_deref(),
        "series_name" => m.series_name.as_deref(),
        _ => None,
    };
    v.map(str::trim).filter(|s| !s.is_empty())
}

/// 按渠道规则检查书稿元数据（确定性、无网络）。
pub fn check_channel(book: &Book, channel: Channel) -> Vec<ChannelIssue> {
    let mut issues = Vec::new();
    if book.chapters.is_empty() {
        issues.push(ChannelIssue {
            severity: IssueSeverity::Error,
            field: "chapters".into(),
            message: "书稿没有可导出的章节".into(),
        });
    }
    for field in channel.required_fields() {
        if meta_field(book, field).is_none() {
            issues.push(ChannelIssue {
                severity: IssueSeverity::Error,
                field: (*field).into(),
                message: format!("{} 渠道要求填写 {}", channel.name().0, field_label(field)),
            });
        }
    }
    // 简介过短只提示，不阻断导出。
    if let Some(desc) = meta_field(book, "description") {
        if desc.chars().count() < 20 {
            issues.push(ChannelIssue {
                severity: IssueSeverity::Warn,
                field: "description".into(),
                message: format!("内容简介偏短（{} 字），渠道详情页展示效果可能不佳", desc.chars().count()),
            });
        }
    }
    // 建议填写项：各渠道的可选增强字段。
    let recommended: &[&str] = match channel {
        Channel::Kdp => &["subject"],
        Channel::AppleBooks => &["isbn", "description"],
        Channel::WechatRead => &["subject", "publisher"],
        Channel::JdRead => &["isbn"],
        Channel::Dangdang => &["isbn"],
        Channel::Publisher => &["description", "publish_date"],
    };
    for field in recommended {
        if meta_field(book, field).is_none() {
            issues.push(ChannelIssue {
                severity: IssueSeverity::Info,
                field: (*field).into(),
                message: format!("建议补充 {}（{} 渠道加分项）", field_label(field), channel.name().0),
            });
        }
    }
    issues
}

fn field_label(field: &str) -> &str {
    match field {
        "title" => "书名",
        "author" => "作者",
        "language" => "语言",
        "description" => "内容简介",
        "subject" => "主题分类",
        "publisher" => "出版社",
        "isbn" => "ISBN",
        "rights" => "版权声明",
        "publish_date" => "出版日期",
        "series_name" => "丛书名",
        other => other,
    }
}

/// 渠道合规汇总（供 CLI / Studio 展示）。
pub fn summarize(issues: &[ChannelIssue]) -> (usize, usize, usize) {
    let errors = issues.iter().filter(|i| i.severity == IssueSeverity::Error).count();
    let warns = issues.iter().filter(|i| i.severity == IssueSeverity::Warn).count();
    let infos = issues.iter().filter(|i| i.severity == IssueSeverity::Info).count();
    (errors, warns, infos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::BookMeta;

    fn book(meta: BookMeta) -> Book {
        let mut b = Book::new(meta);
        b.push(abf_ir::Chapter::new("c0", "第一章"));
        b
    }

    #[test]
    fn parse_accepts_variants() {
        assert_eq!(Channel::parse("KDP"), Some(Channel::Kdp));
        assert_eq!(Channel::parse("apple_books"), Some(Channel::AppleBooks));
        assert_eq!(Channel::parse("wechatread"), Some(Channel::WechatRead));
        assert_eq!(Channel::parse("publisher"), Some(Channel::Publisher));
        assert_eq!(Channel::parse("unknown"), None);
        for c in Channel::ALL {
            assert_eq!(Channel::parse(c.id()), Some(c));
        }
    }

    #[test]
    fn kdp_requires_author_and_description() {
        let b = book(BookMeta {
            title: "书".into(),
            language: Some("zh-CN".into()),
            ..Default::default()
        });
        let issues = check_channel(&b, Channel::Kdp);
        let errors: Vec<&str> = issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Error)
            .map(|i| i.field.as_str())
            .collect();
        assert!(errors.contains(&"author"));
        assert!(errors.contains(&"description"));
        assert!(!errors.contains(&"title"));
    }

    #[test]
    fn complete_book_passes_publisher_channel() {
        let b = book(BookMeta {
            title: "书".into(),
            author: Some("作者".into()),
            language: Some("zh-CN".into()),
            description: Some("这是一段足够长的内容简介，用来通过出版社渠道的元数据检查。".into()),
            isbn: Some("9787000000000".into()),
            publisher: Some("示例出版社".into()),
            rights: Some("保留所有权利".into()),
            publish_date: Some("2026-01".into()),
            ..Default::default()
        });
        let issues = check_channel(&b, Channel::Publisher);
        let (errors, warns, _infos) = summarize(&issues);
        assert_eq!(errors, 0, "完整元数据不应有错误：{issues:?}");
        assert_eq!(warns, 0);
    }

    #[test]
    fn short_description_is_warn_only() {
        let b = book(BookMeta {
            title: "书".into(),
            author: Some("作者".into()),
            language: Some("zh-CN".into()),
            description: Some("太短".into()),
            ..Default::default()
        });
        let issues = check_channel(&b, Channel::Kdp);
        let (errors, warns, _) = summarize(&issues);
        assert_eq!(errors, 0);
        assert!(warns >= 1);
    }

    #[test]
    fn channel_meta_injection() {
        assert!(Channel::Kdp.opf_meta().contains("name=\"cover\""));
        assert!(Channel::AppleBooks.opf_meta().contains("ibooks:specified-fonts"));
        assert!(Channel::WechatRead.opf_meta().is_empty());
        assert_eq!(Channel::Publisher.formats(), &["epub", "pdf"]);
    }
}

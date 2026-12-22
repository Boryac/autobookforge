//! Book IR：书 → 章 → 块 的规范化中间表示。

use serde::{Deserialize, Serialize};

use crate::span::Span;

/// 书籍元信息。扩展字段为可选：由 Bookfile `[book]` 或 Studio 元数据面板填入，
/// 导出时写入 EPUB OPF 并驱动版权页生成。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BookMeta {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// 内容简介：写入 EPUB `dc:description`，兼作封面工坊的封底文案。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_index: Option<String>,
}

/// 整本书的规范表示。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Book {
    pub meta: BookMeta,
    pub chapters: Vec<Chapter>,
}

impl Book {
    /// 以元信息创建空书。
    pub fn new(meta: BookMeta) -> Self {
        Self {
            meta,
            chapters: Vec::new(),
        }
    }

    /// 追加一章。
    pub fn push(&mut self, chapter: Chapter) {
        self.chapters.push(chapter);
    }

    /// 按 id 查找章节。
    pub fn chapter(&self, id: &str) -> Option<&Chapter> {
        self.chapters.iter().find(|c| c.id == id)
    }

    /// 是否没有任何章节。
    pub fn is_empty(&self) -> bool {
        self.chapters.is_empty()
    }

    /// 全书块总数。
    pub fn total_blocks(&self) -> usize {
        self.chapters.iter().map(|c| c.blocks.len()).sum()
    }

    /// 全书字数（按字符计）。
    pub fn word_count(&self) -> usize {
        self.chapters.iter().map(|c| c.word_count()).sum()
    }
}

/// 章。`span` 指向分章前在 Author Source 中的原始区间（若可追溯）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    pub blocks: Vec<Block>,
}

impl Chapter {
    /// 新建空章。
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            span: None,
            blocks: Vec::new(),
        }
    }

    /// 附加原始定位。
    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    /// 追加一个块。
    pub fn push(&mut self, block: Block) {
        self.blocks.push(block);
    }

    /// 本章字数（按字符计）。
    pub fn word_count(&self) -> usize {
        self.blocks.iter().map(Block::text_len).sum()
    }
}

/// 块类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockKind {
    /// 标题，`level` 为层级（1 = 卷 / 章级）。
    Heading { level: u8 },
    /// 普通正文段。
    Paragraph,
    /// 引文块。
    Quote,
    /// 分隔符（如 “* * *”）。
    Separator,
    /// 诗行组：`text` 以 `\n` 分隔各行，按行渲染（不合并折行、不首行缩进）。
    Verse,
    /// 剧本角色台词（`角色：台词` 或 `角色　台词`），不首行缩进、左缩进排版。
    Dialogue,
    /// 舞台指示（`【舞台】……`），居中弱化显示。
    StageDirection,
    /// 教材习题 / 例题 / 答案块（`【习题】……`），带强调边线的独立框。
    Exercise,
    /// 知识点提要框（`【知识点】……`）。
    KnowledgeBox,
    /// 侧边栏 / 边注（`【旁注】……`），小字号弱化显示。
    Sidebar,
}

/// 文本块。`span` 指向该块在 Author Source 中的原始区间。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub kind: BlockKind,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    /// 双语对照译文（`enable_bilingual` 时由摄取配对或调用方填入）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
}

impl Block {
    /// 普通正文段。
    pub fn paragraph(text: impl Into<String>) -> Self {
        Self {
            kind: BlockKind::Paragraph,
            text: text.into(),
            span: None,
            translation: None,
        }
    }

    /// 标题块。
    pub fn heading(level: u8, text: impl Into<String>) -> Self {
        Self {
            kind: BlockKind::Heading { level },
            text: text.into(),
            span: None,
            translation: None,
        }
    }

    /// 诗行组块；各行以 `\n` 连接保存。
    pub fn verse<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            kind: BlockKind::Verse,
            text: lines.into_iter().collect::<Vec<_>>().join("\n"),
            span: None,
            translation: None,
        }
    }

    fn of_kind(kind: BlockKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            span: None,
            translation: None,
        }
    }

    /// 剧本角色台词块。
    pub fn dialogue(text: impl Into<String>) -> Self {
        Self::of_kind(BlockKind::Dialogue, text)
    }

    /// 舞台指示块。
    pub fn stage_direction(text: impl Into<String>) -> Self {
        Self::of_kind(BlockKind::StageDirection, text)
    }

    /// 教材习题 / 例题块。
    pub fn exercise(text: impl Into<String>) -> Self {
        Self::of_kind(BlockKind::Exercise, text)
    }

    /// 知识点提要框块。
    pub fn knowledge(text: impl Into<String>) -> Self {
        Self::of_kind(BlockKind::KnowledgeBox, text)
    }

    /// 侧边栏 / 边注块。
    pub fn sidebar(text: impl Into<String>) -> Self {
        Self::of_kind(BlockKind::Sidebar, text)
    }

    /// 附加原始定位。
    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    /// 附加双语对照译文。
    pub fn with_translation(mut self, translation: impl Into<String>) -> Self {
        self.translation = Some(translation.into());
        self
    }

    /// 文本字符数。
    pub fn text_len(&self) -> usize {
        self.text.chars().count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_book() -> Book {
        let mut book = Book::new(BookMeta {
            title: "测试书".into(),
            author: Some("某作者".into()),
            language: Some("zh-CN".into()),
            ..Default::default()
        });

        let mut ch1 = Chapter::new("ch1", "第一章").with_span(Span::new(0, 20));
        ch1.push(Block::heading(1, "第一章").with_span(Span::new(0, 5)));
        ch1.push(Block::paragraph("这是正文第一段。"));
        ch1.push(Block::paragraph("这是正文第二段。"));

        let mut ch2 = Chapter::new("ch2", "第二章");
        ch2.push(Block::heading(1, "第二章"));
        ch2.push(Block::paragraph("第二章正文。"));

        book.push(ch1);
        book.push(ch2);
        book
    }

    #[test]
    fn build_and_query_book() {
        let book = sample_book();
        assert_eq!(book.chapters.len(), 2);
        assert!(!book.is_empty());
        assert_eq!(book.total_blocks(), 5);
        assert_eq!(book.chapter("ch2").unwrap().title, "第二章");
        assert!(book.chapter("missing").is_none());
    }

    #[test]
    fn word_count_counts_chars() {
        let book = sample_book();
        // ch1: "第一章"(3) + "这是正文第一段。"(8) + "这是正文第二段。"(8) = 19
        assert_eq!(book.chapters[0].word_count(), 19);
        // 章节 span 保留
        assert_eq!(book.chapters[0].span, Some(Span::new(0, 20)));
    }

    #[test]
    fn serde_roundtrip() {
        let book = sample_book();
        let json = serde_json::to_string(&book).expect("序列化");
        let back: Book = serde_json::from_str(&json).expect("反序列化");
        assert_eq!(book, back);
    }
}

//! 块级语义分类：标题 / 正文 / 引文 / 分隔符 / 诗行组 / 注音（ruby）/ 特殊块，
//! 以及文档级竖排 / 双语开关。

use abf_ir::{Block, BlockKind};

/// 布局设置（文档级）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutSettings {
    /// 竖排（vertical-rl）。
    pub vertical: bool,
    /// 启用注音（ruby）识别。
    pub enable_ruby: bool,
    /// 启用双语对照。
    pub enable_bilingual: bool,
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            vertical: false,
            enable_ruby: true,
            enable_bilingual: false,
        }
    }
}

/// 块级语义分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockClass {
    Heading { level: u8 },
    Paragraph,
    Quote,
    Separator,
    Verse,
    /// 剧本角色台词。
    Dialogue,
    /// 舞台指示。
    StageDirection,
    /// 教材习题 / 例题块。
    Exercise,
    /// 知识点提要框。
    KnowledgeBox,
    /// 侧边栏 / 边注。
    Sidebar,
    Ruby,
    Special,
}

impl BlockClass {
    /// 对应的 CSS class 字符串。
    pub fn css_class(&self) -> String {
        match self {
            BlockClass::Heading { level } => format!("abf-heading abf-h{level}"),
            BlockClass::Paragraph => "abf-paragraph".to_string(),
            BlockClass::Quote => "abf-quote".to_string(),
            BlockClass::Separator => "abf-separator".to_string(),
            BlockClass::Verse => "abf-verse".to_string(),
            BlockClass::Dialogue => "abf-dialogue".to_string(),
            BlockClass::StageDirection => "abf-stage-direction".to_string(),
            BlockClass::Exercise => "abf-exercise".to_string(),
            BlockClass::KnowledgeBox => "abf-knowledge".to_string(),
            BlockClass::Sidebar => "abf-sidebar".to_string(),
            BlockClass::Ruby => "abf-ruby".to_string(),
            BlockClass::Special => "abf-special".to_string(),
        }
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
}

/// 分隔符文本（如 `* * *`、`——`、`···`）。
fn is_separator_text(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 40 {
        return false;
    }
    let mut markers = 0;
    for c in t.chars() {
        match c {
            '*' | '-' | '—' | '=' | '~' | '·' | '.' | '＊' | '☆' | '★' | '❀' => markers += 1,
            c if c.is_whitespace() => {}
            _ => return false,
        }
    }
    markers >= 3
}

/// 注音（ruby）启发式：CJK 后紧跟 ASCII/拉丁括注，如 `汉字(hanzi)`。
fn looks_ruby(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            // 找右括号
            let mut j = i + 1;
            let mut has_latin = false;
            while j < bytes.len() && bytes[j] != b')' {
                if bytes[j].is_ascii_alphabetic() {
                    has_latin = true;
                }
                j += 1;
            }
            if j < bytes.len() && has_latin {
                // 左括号前需存在 CJK 字符
                if text[..i].chars().any(is_cjk) {
                    return true;
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    false
}

/// 段落文本上的语义标签前缀（EPUB 摄取 / Studio 编辑后的回退识别）。
fn tagged_paragraph_class(text: &str) -> Option<BlockClass> {
    let t = text.trim_start();
    const TABLE: &[(&str, BlockClass)] = &[
        ("【舞台】", BlockClass::StageDirection),
        ("【舞台指示】", BlockClass::StageDirection),
        ("【习题】", BlockClass::Exercise),
        ("【练习】", BlockClass::Exercise),
        ("【例题】", BlockClass::Exercise),
        ("【答案】", BlockClass::Exercise),
        ("【思考题】", BlockClass::Exercise),
        ("【知识点】", BlockClass::KnowledgeBox),
        ("【要点】", BlockClass::KnowledgeBox),
        ("【提要】", BlockClass::KnowledgeBox),
        ("【小结】", BlockClass::KnowledgeBox),
        ("【旁注】", BlockClass::Sidebar),
        ("【边注】", BlockClass::Sidebar),
        ("【侧栏】", BlockClass::Sidebar),
    ];
    TABLE
        .iter()
        .find(|(tag, _)| t.starts_with(tag))
        .map(|(_, class)| *class)
}

/// 对单个块分类。
pub fn classify(block: &Block, settings: &LayoutSettings) -> BlockClass {
    match block.kind {
        BlockKind::Heading { level } => BlockClass::Heading { level },
        BlockKind::Quote => BlockClass::Quote,
        BlockKind::Separator => BlockClass::Separator,
        BlockKind::Verse => BlockClass::Verse,
        BlockKind::Dialogue => BlockClass::Dialogue,
        BlockKind::StageDirection => BlockClass::StageDirection,
        BlockKind::Exercise => BlockClass::Exercise,
        BlockKind::KnowledgeBox => BlockClass::KnowledgeBox,
        BlockKind::Sidebar => BlockClass::Sidebar,
        BlockKind::Paragraph => {
            if is_separator_text(&block.text) {
                BlockClass::Separator
            } else if let Some(tagged) = tagged_paragraph_class(&block.text) {
                tagged
            } else if settings.enable_ruby && looks_ruby(&block.text) {
                BlockClass::Ruby
            } else if block.text.starts_with("注：") || block.text.starts_with("注:") {
                BlockClass::Special
            } else {
                BlockClass::Paragraph
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(text: &str) -> Block {
        Block::paragraph(text)
    }

    #[test]
    fn heading_preserved() {
        let b = Block::heading(2, "第一章");
        assert_eq!(
            classify(&b, &LayoutSettings::default()),
            BlockClass::Heading { level: 2 }
        );
    }

    #[test]
    fn separator_detected() {
        assert_eq!(
            classify(&p("* * *"), &LayoutSettings::default()),
            BlockClass::Separator
        );
        assert_eq!(
            classify(&p("————————"), &LayoutSettings::default()),
            BlockClass::Separator
        );
    }

    #[test]
    fn ruby_detected_when_enabled() {
        let s = LayoutSettings::default();
        assert_eq!(classify(&p("汉字(hànzì)之美"), &s), BlockClass::Ruby);
        let off = LayoutSettings {
            enable_ruby: false,
            ..LayoutSettings::default()
        };
        assert_eq!(classify(&p("汉字(hànzì)之美"), &off), BlockClass::Paragraph);
    }

    #[test]
    fn special_note_detected() {
        assert_eq!(
            classify(&p("注：此为脚注"), &LayoutSettings::default()),
            BlockClass::Special
        );
    }

    #[test]
    fn css_class_names() {
        assert_eq!(
            BlockClass::Heading { level: 1 }.css_class(),
            "abf-heading abf-h1"
        );
        assert_eq!(BlockClass::Paragraph.css_class(), "abf-paragraph");
    }

    #[test]
    fn semantic_blocks_classify() {
        let s = LayoutSettings::default();
        assert_eq!(classify(&Block::dialogue("先生：你好。"), &s), BlockClass::Dialogue);
        assert_eq!(classify(&Block::stage_direction("【舞台】灯亮"), &s), BlockClass::StageDirection);
        assert_eq!(classify(&Block::exercise("【习题】仿写"), &s), BlockClass::Exercise);
        assert_eq!(classify(&Block::knowledge("【知识点】比喻"), &s), BlockClass::KnowledgeBox);
        assert_eq!(classify(&Block::sidebar("【旁注】参见"), &s), BlockClass::Sidebar);
        // 段落文本上的标签前缀回退识别（EPUB 摄取 / 编辑后 AST）。
        assert_eq!(classify(&p("【例题】求值"), &s), BlockClass::Exercise);
        assert_eq!(classify(&p("【要点】先审题"), &s), BlockClass::KnowledgeBox);
        assert_eq!(classify(&p("【边注】补充"), &s), BlockClass::Sidebar);
        assert_eq!(BlockClass::Exercise.css_class(), "abf-exercise");
        assert_eq!(BlockClass::StageDirection.css_class(), "abf-stage-direction");
    }
}

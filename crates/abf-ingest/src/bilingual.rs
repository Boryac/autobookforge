//! 双语对照配对：把「原文段 + 紧随的译文段」合并为单一 [`abf_ir::Block`] 的
//! `translation` 字段（`enable_bilingual` 时由管线按需调用，默认不执行）。
//!
//! 配对启发式（保守）：
//! - 原文段以 CJK 为主、下一段以拉丁字母为主（或带 `译：` / `译文：` / `Translation:`
//!   前缀），两者均为段落块；
//! - 译文段文本并入原文段后**移除**，避免重复渲染。

use abf_ir::{BlockKind, Book};

fn count_scripts(s: &str) -> (usize, usize) {
    let mut cjk = 0usize;
    let mut latin = 0usize;
    for c in s.chars() {
        if matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF) {
            cjk += 1;
        } else if c.is_ascii_alphabetic() {
            latin += 1;
        }
    }
    (cjk, latin)
}

fn strip_translation_marker(s: &str) -> Option<&str> {
    const MARKERS: [&str; 5] = ["译：", "译文：", "译文:", "译:", "Translation:"];
    for m in MARKERS {
        if let Some(rest) = s.strip_prefix(m) {
            return Some(rest.trim_start());
        }
    }
    None
}

/// 对全书执行双语段配对，返回合并的段对数。
pub fn pair_bilingual(book: &mut Book) -> usize {
    let mut paired = 0usize;
    for ch in &mut book.chapters {
        let mut i = 0usize;
        while i + 1 < ch.blocks.len() {
            let cur_is_paragraph = matches!(ch.blocks[i].kind, BlockKind::Paragraph);
            let next_is_translatable = matches!(
                ch.blocks[i + 1].kind,
                BlockKind::Paragraph | BlockKind::Quote
            );
            if !cur_is_paragraph || !next_is_translatable {
                i += 1;
                continue;
            }
            let (cur_cjk, cur_latin) = count_scripts(&ch.blocks[i].text);
            let next_text = ch.blocks[i + 1].text.clone();
            let (next_cjk, next_latin) = count_scripts(&next_text);
            let marker = strip_translation_marker(&next_text);

            let next_is_translation = match marker {
                Some(stripped) => !stripped.is_empty(),
                None => cur_cjk > cur_latin && next_latin > next_cjk,
            };
            if !next_is_translation {
                i += 1;
                continue;
            }

            let translation = marker.unwrap_or(&next_text).to_string();
            ch.blocks[i].translation = Some(translation);
            ch.blocks.remove(i + 1);
            paired += 1;
            // 不前进：连续多段译文不应发生，但保持位置重新评估更安全。
            i += 1;
        }
    }
    paired
}

#[cfg(test)]
mod tests {
    use super::*;
    use abf_ir::{Block, BookMeta, Chapter};

    fn book_with(texts: &[&str]) -> Book {
        let mut ch = Chapter::new("c1", "第一章");
        for t in texts {
            ch.push(Block::paragraph(*t));
        }
        let mut b = Book::new(BookMeta {
            title: "双语测试".into(),
            ..Default::default()
        });
        b.push(ch);
        b
    }

    #[test]
    fn pairs_cjk_then_latin() {
        let mut b = book_with(&["这是原文第一段。", "This is the first paragraph.", "独立中文段。"]);
        let n = pair_bilingual(&mut b);
        assert_eq!(n, 1);
        assert_eq!(b.chapters[0].blocks.len(), 2);
        assert_eq!(
            b.chapters[0].blocks[0].translation.as_deref(),
            Some("This is the first paragraph.")
        );
        assert!(b.chapters[0].blocks[1].translation.is_none());
    }

    #[test]
    fn pairs_marker_prefixed() {
        let mut b = book_with(&["原文段落。", "译文：这是对应译文。"]);
        let n = pair_bilingual(&mut b);
        assert_eq!(n, 1);
        assert_eq!(
            b.chapters[0].blocks[0].translation.as_deref(),
            Some("这是对应译文。")
        );
    }

    #[test]
    fn does_not_pair_prose_runs() {
        let mut b = book_with(&["全中文第一段。", "全中文第二段。"]);
        assert_eq!(pair_bilingual(&mut b), 0);
        assert_eq!(b.chapters[0].blocks.len(), 2);
    }
}

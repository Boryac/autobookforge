//! Author Source Layer（作者源层）：只读原稿 + Span 定位。

use crate::span::Span;

/// 作者源层。
///
/// 只读不变量：一经构造即不可变。任何审校 / 剥离 / 插入都只能以
/// [`crate::overlay::Overlay`] 叠加，绝不回写本层，从而保证：
/// - 任意编辑可回溯到原始字节位置；
/// - 随时可“剥离”叠加层还原为纯净原稿；
/// - 多轮审校互不污染原文。
#[derive(Debug, Clone)]
pub struct AuthorSource {
    text: String,
}

impl AuthorSource {
    /// 由原稿全文构造。
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    /// 只读全文。
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// 全文字节长度。
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// 按 Span 切片；越界 / 非边界返回 `None`。
    pub fn slice(&self, span: Span) -> Option<&str> {
        span.slice(&self.text)
    }

    /// 全文区间。
    pub fn full_span(&self) -> Span {
        Span::new(0, self.text.len())
    }

    /// 定位子串首次出现的位置（字节偏移）。
    pub fn find(&self, needle: &str) -> Option<Span> {
        self.text
            .find(needle)
            .map(|start| Span::new(start, start + needle.len()))
    }

    /// 校验 span 是否越界且落在字符边界上。
    pub(crate) fn is_valid_boundary(&self, span: Span) -> bool {
        span.start <= span.end
            && span.end <= self.text.len()
            && self.text.is_char_boundary(span.start)
            && self.text.is_char_boundary(span.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readonly_slice_and_find() {
        let src = AuthorSource::new("第一章 广告词 正文开始");
        let span = src.find("广告词").expect("应能定位");
        assert_eq!(src.slice(span), Some("广告词"));
        assert_eq!(span.start, "第一章 ".len());
    }

    #[test]
    fn full_span_covers_whole_text() {
        let src = AuthorSource::new("abc");
        assert_eq!(src.full_span(), Span::new(0, 3));
        assert_eq!(src.slice(src.full_span()), Some("abc"));
    }
}

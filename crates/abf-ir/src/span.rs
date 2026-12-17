//! 字节区间定位（Span）。

use serde::{Deserialize, Serialize};

/// 相对 Author Source 全文的字节区间 `[start, end)`。
///
/// 约定与 Rust 字符串语义一致：偏移以 **UTF-8 字节**计，必须落在字符边界上。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    /// 构造区间 `[start, end)`。
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// 零宽区间（用于插入点定位）。
    pub const fn empty(at: usize) -> Self {
        Self { start: at, end: at }
    }

    /// 区间字节长度。
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// 是否为零宽 / 非法（end <= start）。
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    /// 偏移是否落在区间内。
    pub fn contains(&self, offset: usize) -> bool {
        offset >= self.start && offset < self.end
    }

    /// 与另一区间是否发生重叠（零宽区间与严格内部点视为重叠）。
    pub fn overlaps(&self, other: &Span) -> bool {
        self.start < other.end && other.start < self.end
    }

    /// 从文本切片；越界或非字符边界返回 `None`。
    pub fn slice<'a>(&self, text: &'a str) -> Option<&'a str> {
        text.get(self.start..self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_geometry() {
        let s = Span::new(2, 6);
        assert_eq!(s.len(), 4);
        assert!(!s.is_empty());
        assert!(s.contains(2));
        assert!(s.contains(5));
        assert!(!s.contains(6));
    }

    #[test]
    fn overlap_detection() {
        assert!(Span::new(0, 4).overlaps(&Span::new(3, 8)));
        assert!(!Span::new(0, 4).overlaps(&Span::new(4, 8)));
        assert!(!Span::new(0, 4).overlaps(&Span::new(5, 8)));
    }

    #[test]
    fn slice_respects_char_boundary() {
        let text = "中文abc";
        // “中” 占 3 字节：0..3
        assert_eq!(Span::new(0, 3).slice(text), Some("中"));
        // 非字符边界 → None
        assert_eq!(Span::new(0, 1).slice(text), None);
    }
}

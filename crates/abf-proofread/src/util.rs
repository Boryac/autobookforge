//! 小工具：区间重叠判断等。

use abf_ir::Span;

/// `span` 是否与 `list` 中任一区间重叠（用于跳过受保护区 / 已占用区间）。
pub(crate) fn overlaps_any(span: Span, list: &[Span]) -> bool {
    list.iter().any(|s| s.overlaps(&span))
}

/// 判断 `[start, end)` 是否完全落在某个受保护区之内。
pub(crate) fn inside_any(start: usize, end: usize, regions: &[Span]) -> bool {
    regions.iter().any(|r| start >= r.start && end <= r.end)
}

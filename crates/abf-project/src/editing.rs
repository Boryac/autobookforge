//! 编辑会话：把 `abf-ir` 的 Command Pattern（Undo/Redo）接入工程层。
//!
//! [`EditSession`] 持有只读作者源 + 编辑叠加层 + 命令栈，提供审校 / 剥离 / 插入
//! 以及撤销 / 重做，最终可求得“生效文本”。所有编辑都以 Span 定位、可回滚。

use abf_ir::{AddOverlayOp, AuthorSource, CommandStack, Overlay, OverlayError, OverlayOp, Span};

/// 编辑会话。
#[derive(Debug)]
pub struct EditSession {
    source: AuthorSource,
    overlay: Overlay,
    stack: CommandStack,
}

impl EditSession {
    /// 由作者源创建。
    pub fn new(source: AuthorSource) -> Self {
        Self {
            source,
            overlay: Overlay::new(),
            stack: CommandStack::new(),
        }
    }

    /// 只读作者源。
    pub fn source(&self) -> &AuthorSource {
        &self.source
    }

    /// 当前叠加层。
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    /// 生效文本。
    pub fn effective_text(&self) -> Result<String, OverlayError> {
        self.overlay.apply(&self.source)
    }

    /// 审校：替换区间。
    pub fn review(&mut self, span: Span, replacement: impl Into<String>) {
        self.stack.execute(
            Box::new(AddOverlayOp::new(OverlayOp::review(span, replacement))),
            &mut self.overlay,
        );
    }

    /// 剥离：删除区间。
    pub fn strip(&mut self, span: Span) {
        self.stack.execute(
            Box::new(AddOverlayOp::new(OverlayOp::strip(span))),
            &mut self.overlay,
        );
    }

    /// 插入：零宽点插入。
    pub fn insert(&mut self, at: usize, text: impl Into<String>) {
        self.stack.execute(
            Box::new(AddOverlayOp::new(OverlayOp::insert(at, text))),
            &mut self.overlay,
        );
    }

    /// 撤销一步。
    pub fn undo(&mut self) -> bool {
        self.stack.undo(&mut self.overlay)
    }

    /// 重做一步。
    pub fn redo(&mut self) -> bool {
        self.stack.redo(&mut self.overlay)
    }

    /// 是否可撤销。
    pub fn can_undo(&self) -> bool {
        self.stack.can_undo()
    }

    /// 是否可重做。
    pub fn can_redo(&self) -> bool {
        self.stack.can_redo()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_and_undo() {
        let src = AuthorSource::new("中文广告正文");
        let mut s = EditSession::new(src);
        // “广告” 位于 6..12
        s.strip(Span::new(6, 12));
        assert_eq!(s.effective_text().unwrap(), "中文正文");
        assert!(s.can_undo());
        assert!(s.undo());
        assert_eq!(s.effective_text().unwrap(), "中文广告正文");
        assert!(s.can_redo());
        assert!(s.redo());
        assert_eq!(s.effective_text().unwrap(), "中文正文");
    }

    #[test]
    fn multiple_edits_reversible() {
        let src = AuthorSource::new("一二三四");
        let mut s = EditSession::new(src);
        s.review(Span::new(0, 3), "壹"); // 一 -> 壹
        s.review(Span::new(3, 6), "贰"); // 二 -> 贰
        assert_eq!(s.effective_text().unwrap(), "壹贰三四");
        s.undo();
        s.undo();
        assert_eq!(s.effective_text().unwrap(), "一二三四");
    }
}

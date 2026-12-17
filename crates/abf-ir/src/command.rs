//! Command Pattern：编辑叠加层的 Undo / Redo。
//!
//! 每个 [`Command`] 封装一次对 [`Overlay`] 的原子改动，[`CommandStack`] 维护
//! undo / redo 两条栈。执行新命令会清空 redo 栈（标准编辑语义）。
//!
//! M1 仅提供 [`AddOverlayOp`] 这一最小命令骨架；后续可扩展 Remove / Batch /
//! 审校批注等命令，接口保持不变。

use crate::overlay::{Overlay, OverlayOp};

/// 可撤销命令。
pub trait Command: std::fmt::Debug {
    /// 命令名（用于日志 / UI 展示）。
    fn label(&self) -> &str;
    /// 正向执行（redo 时同样调用）。
    fn apply(&mut self, overlay: &mut Overlay);
    /// 反向撤销。
    fn undo(&mut self, overlay: &mut Overlay);
}

/// 最小命令：向叠加层追加一个操作。
#[derive(Debug)]
pub struct AddOverlayOp {
    op: OverlayOp,
}

impl AddOverlayOp {
    /// 构造命令。
    pub fn new(op: OverlayOp) -> Self {
        Self { op }
    }
}

impl Command for AddOverlayOp {
    fn label(&self) -> &str {
        "add-overlay-op"
    }

    fn apply(&mut self, overlay: &mut Overlay) {
        overlay.push(self.op.clone());
    }

    fn undo(&mut self, overlay: &mut Overlay) {
        overlay.pop();
    }
}

/// 撤销 / 重做栈。
#[derive(Debug, Default)]
pub struct CommandStack {
    undo_stack: Vec<Box<dyn Command>>,
    redo_stack: Vec<Box<dyn Command>>,
}

impl CommandStack {
    /// 空栈。
    pub fn new() -> Self {
        Self::default()
    }

    /// 执行命令：正向应用、压入 undo 栈、清空 redo 栈。
    pub fn execute(&mut self, mut cmd: Box<dyn Command>, overlay: &mut Overlay) {
        cmd.apply(overlay);
        self.undo_stack.push(cmd);
        self.redo_stack.clear();
    }

    /// 撤销一步；成功返回 `true`。
    pub fn undo(&mut self, overlay: &mut Overlay) -> bool {
        if let Some(mut cmd) = self.undo_stack.pop() {
            cmd.undo(overlay);
            self.redo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    /// 重做一步；成功返回 `true`。
    pub fn redo(&mut self, overlay: &mut Overlay) -> bool {
        if let Some(mut cmd) = self.redo_stack.pop() {
            cmd.apply(overlay);
            self.undo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    /// 是否可撤销。
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// 是否可重做。
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// undo 栈深度。
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    /// redo 栈深度。
    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::AuthorSource;
    use crate::span::Span;

    #[test]
    fn execute_undo_redo_cycle() {
        let source = AuthorSource::new("中文广告正文");
        let mut overlay = Overlay::new();
        let mut stack = CommandStack::new();

        // 审校一处
        stack.execute(
            Box::new(AddOverlayOp::new(OverlayOp::strip(Span::new(6, 12)))),
            &mut overlay,
        );
        assert_eq!(overlay.len(), 1);
        assert_eq!(overlay.apply(&source).unwrap(), "中文正文");
        assert!(stack.can_undo());
        assert!(!stack.can_redo());

        // 撤销
        assert!(stack.undo(&mut overlay));
        assert_eq!(overlay.len(), 0);
        assert_eq!(overlay.apply(&source).unwrap(), "中文广告正文");
        assert!(stack.can_redo());

        // 重做
        assert!(stack.redo(&mut overlay));
        assert_eq!(overlay.len(), 1);
        assert_eq!(overlay.apply(&source).unwrap(), "中文正文");
    }

    #[test]
    fn new_command_clears_redo() {
        let mut overlay = Overlay::new();
        let mut stack = CommandStack::new();

        stack.execute(
            Box::new(AddOverlayOp::new(OverlayOp::strip(Span::new(0, 1)))),
            &mut overlay,
        );
        stack.undo(&mut overlay);
        assert!(stack.can_redo());

        // 新命令应清空 redo 栈
        stack.execute(
            Box::new(AddOverlayOp::new(OverlayOp::strip(Span::new(1, 2)))),
            &mut overlay,
        );
        assert!(!stack.can_redo());
        assert_eq!(stack.undo_len(), 1);
        assert_eq!(stack.redo_len(), 0);
    }

    #[test]
    fn undo_on_empty_returns_false() {
        let mut overlay = Overlay::new();
        let mut stack = CommandStack::new();
        assert!(!stack.undo(&mut overlay));
        assert!(!stack.redo(&mut overlay));
    }
}

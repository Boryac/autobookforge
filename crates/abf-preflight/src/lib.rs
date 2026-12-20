//! # abf-preflight —— 出版前体检中心
//!
//! Diagnostic & Fix Bus：全部检查器产出统一 [`Diagnostic`]，汇总至 [`PreflightCenter`]，
//! **绿灯全亮才签发**（无 error 即 `ready`）。可自动修复项由 [`FixBus`] 汇总为结构化
//! 修复清单，交由底层执行。

pub mod center;
pub mod checks;
pub mod compat;
pub mod diagnostic;
pub mod fix;

pub use center::{FixBus, GateReport, GateSummary, PreflightCenter};
pub use checks::{run as run_checks, PreflightOptions};
pub use compat::{analyze as analyze_compat, CompatCell, CompatMatrix, CompatRow, CompatStatus, FeatureFlags, ReaderProfile};
pub use diagnostic::{Diagnostic, Location, Severity, SuggestedFix};
pub use fix::{FixBusExec, FixOutcome};

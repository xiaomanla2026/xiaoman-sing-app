//! 2026-12-27 · 06 Step 3：按域的 handler 模块。
//!
//! 每个子模块里的 `pub(crate)` 项在这里统一重导出；`routes.rs` 用 `use crate::http::handlers::*;`。

pub(crate) mod common;
pub(crate) mod edit;
pub(crate) mod learn;
pub(crate) mod library;
pub(crate) mod misc;
pub(crate) mod settings;

pub(crate) use common::*;
pub(crate) use edit::*;
pub(crate) use learn::*;
pub(crate) use library::*;
pub(crate) use misc::*;
pub(crate) use settings::*;

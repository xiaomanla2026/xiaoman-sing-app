//! 2026-12-27 · 06 壳模块拆分（Step 1）：HTTP 基础件——协议小件、同源防护、静态资源。
//!
//! 从 `shell_http.rs` 原样搬出；URL / 状态码 / 响应体一律不变。
//! `shell_http.rs` 仍是服务入口（`pub fn start` / `pub fn start_on`），并 `pub(crate) use` 重导出
//! `write_raw` / `write_json` / `write_json_ns` / `json_body`，其它 `*_svc.rs` 的 `crate::shell_http::write_json` 不受影响。
//!
//! 后续 Step 2（分派 → `routes.rs`）与 Step 3（handler → `handlers/*.rs`）会继续往这里搬。

pub(crate) mod guard;
pub(crate) mod handlers;
pub(crate) mod protocol;
pub(crate) mod routes;
pub(crate) mod static_files;

//! 静态资源：`/`、`/ui/*` 的查找与 MIME。2026-12-27 从 `shell_http.rs` 原样搬出（06 Step 1）。
//!
//! 查找顺序不变：先 `ui_dir/<rel>`，再 `ui_dir/app/<rel>`；`/` 与 `/ui/`、以 `/` 结尾的路径补 `index.html`；
//! 含 `..` 或 `\` 一律拒绝（不做路径规范化，直接 None）。

use std::fs;
use std::path::Path;

pub(crate) fn find_static(ui_dir: &Path, path: &str) -> Option<(Vec<u8>, &'static str)> {
    let rel = if path == "/" { "index.html".to_string() } else { path.strip_prefix("/ui/").unwrap_or("").to_string() };
    let mut rel = rel.trim_start_matches('/').to_string();
    if rel.is_empty() {
        rel = "index.html".to_string();
    }
    if rel.ends_with('/') {
        rel.push_str("index.html");
    }
    if rel.contains("..") || rel.contains('\\') {
        return None;
    }
    for cand in [ui_dir.join(&rel), ui_dir.join("app").join(&rel)] {
        if cand.is_file() {
            if let Ok(data) = fs::read(&cand) {
                return Some((data, mime_for(&cand)));
            }
        }
    }
    None
}

fn mime_for(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript",
        "css" => "text/css",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::{find_static, mime_for};
    use std::fs;
    use std::path::{Path, PathBuf};

    fn tmp_ui(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("xm-http-static-test-{}-{}-{}", tag, std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("app").join("assets")).unwrap();
        fs::write(p.join("index.html"), b"<html>root</html>").unwrap();
        fs::write(p.join("app").join("index.html"), b"<html>app</html>").unwrap();
        fs::write(p.join("app").join("assets").join("x.js"), b"console.log(1)").unwrap();
        fs::write(p.join("app").join("y.css"), b"body{}").unwrap();
        fs::write(p.join("app").join("present.txt"), b"hi").unwrap();
        p
    }

    #[test]
    fn serves_root_and_ui_assets_with_mime() {
        let ui = tmp_ui("a");
        let (d, m) = find_static(&ui, "/").expect("root → index.html");
        assert_eq!(d, b"<html>root</html>");
        assert_eq!(m, "text/html; charset=utf-8");

        let (d, m) = find_static(&ui, "/ui/").expect("/ui/ → index.html");
        assert!(d.starts_with(b"<html>"));
        assert_eq!(m, "text/html; charset=utf-8");

        // 先 ui/<rel> 没有 → 回落到 ui/app/<rel>（bundle-runtime/ui 的实际布局：ui/app/{index.html,assets/*}）
        let (d, m) = find_static(&ui, "/ui/assets/x.js").expect("ui/app/assets/x.js");
        assert_eq!(d, b"console.log(1)");
        assert_eq!(m, "application/javascript");

        let (_, m) = find_static(&ui, "/ui/y.css").expect("ui/app/y.css");
        assert_eq!(m, "text/css");

        // 直接指到 app 子目录的路径命中第一候选
        let (d, _) = find_static(&ui, "/ui/app/index.html").expect("ui/app/index.html");
        assert_eq!(d, b"<html>app</html>");

        let _ = fs::remove_dir_all(&ui);
    }

    #[test]
    fn rejects_traversal_backslash_and_missing() {
        let ui = tmp_ui("b");
        assert!(find_static(&ui, "/ui/../index.html").is_none());
        assert!(find_static(&ui, "/ui/..").is_none());
        assert!(find_static(&ui, "/ui/app/../index.html").is_none());
        assert!(find_static(&ui, "/ui/a\\b.js").is_none());
        assert!(find_static(&ui, "/ui/app\\index.html").is_none());
        assert!(find_static(&ui, "/ui/nope.js").is_none());
        // 注意：find_static 只由 handle_conn 对 "/" 与 "/ui/*" 调用；非 /ui/ 路径（如 "/other"）不在契约内（会空 rel → index.html）。
        let _ = fs::remove_dir_all(&ui);
    }

    #[test]
    fn mime_table() {
        assert_eq!(mime_for(Path::new("index.html")), "text/html; charset=utf-8");
        assert_eq!(mime_for(Path::new("a.JS")), "application/javascript");
        assert_eq!(mime_for(Path::new("f.woff2")), "font/woff2");
        assert_eq!(mime_for(Path::new("p.jpg")), "image/jpeg");
        assert_eq!(mime_for(Path::new("p.jpeg")), "image/jpeg");
        assert_eq!(mime_for(Path::new("m.map")), "application/json");
        assert_eq!(mime_for(Path::new("noext")), "application/octet-stream");
        assert_eq!(mime_for(Path::new("weird.xyz")), "application/octet-stream");
    }
}

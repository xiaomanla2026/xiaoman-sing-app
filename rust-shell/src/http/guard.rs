//! 同源防护（同 shell.mjs localApiAllowed）。2026-12-27 从 `shell_http.rs` 原样搬出（06 Step 1）。
//!
//! 端口改为参数 `bound_port`（原来是 `bound_port()` 全局读），逻辑不变：
//! - Host 必须 `127.0.0.1:<port>` 或 `localhost:<port>`（大小写不敏感：值先转小写）；
//! - Origin 有且非空时，必须等于 `http://<host>`；
//! - Sec-Fetch-Site 有且非空时 ∈ {same-origin, none}；
//! - 非 GET/HEAD/OPTIONS（且非 `/api/quit`）必须 content-type 含 `application/json`。

pub(crate) fn local_api_allowed(method: &str, path: &str, headers: &[(String, String)], bound_port: u16) -> bool {
    let g = |n: &str| headers.iter().find(|(k, _)| k == n).map(|(_, v)| v.to_ascii_lowercase());
    let Some(host) = g("host") else { return false };
    if host != format!("127.0.0.1:{}", bound_port) && host != format!("localhost:{}", bound_port) {
        return false;
    }
    if let Some(origin) = g("origin") {
        if !origin.is_empty() && origin != format!("http://{}", host) {
            return false;
        }
    }
    if let Some(site) = g("sec-fetch-site") {
        if !site.is_empty() && site != "same-origin" && site != "none" {
            return false;
        }
    }
    let m = method.to_ascii_uppercase();
    if !["GET", "HEAD", "OPTIONS"].contains(&m.as_str()) && path != "/api/quit" {
        let ct = g("content-type").unwrap_or_default();
        if !ct.contains("application/json") {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::local_api_allowed;

    const PORT: u16 = 17890;
    const H: &str = "127.0.0.1:17890";

    fn hs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.to_string())).collect()
    }
    fn ok(method: &str, path: &str, pairs: &[(&str, &str)]) -> bool {
        local_api_allowed(method, path, &hs(pairs), PORT)
    }

    #[test]
    fn allows_plain_local_get() {
        assert!(ok("GET", "/api/status", &[("host", H)]));
        assert!(ok("HEAD", "/api/status", &[("host", H)]));
        assert!(ok("OPTIONS", "/api/status", &[("host", H)]));
    }

    #[test]
    fn accepts_localhost_and_case_insensitive_host() {
        assert!(ok("GET", "/api/status", &[("Host", "localhost:17890")]));
        assert!(ok("GET", "/api/status", &[("HOST", "LOCALHOST:17890")]));
        assert!(ok("GET", "/api/status", &[("host", "127.0.0.1:17890")]));
    }

    #[test]
    fn rejects_foreign_or_missing_host() {
        assert!(!ok("GET", "/api/status", &[]));
        assert!(!ok("GET", "/api/status", &[("host", "evil.example:17890")]));
        assert!(!ok("GET", "/api/status", &[("host", "192.168.1.5:17890")]));
        assert!(!ok("GET", "/api/status", &[("host", "127.0.0.1:17900")]));
        assert!(!ok("GET", "/api/status", &[("host", "127.0.0.1")]));
    }

    #[test]
    fn origin_must_equal_host_when_present() {
        assert!(ok("GET", "/api/status", &[("host", H), ("origin", "http://127.0.0.1:17890")]));
        assert!(ok("GET", "/api/status", &[("host", H), ("origin", "")]));
        assert!(!ok("GET", "/api/status", &[("host", H), ("origin", "http://evil.example")]));
        assert!(!ok("GET", "/api/status", &[("host", H), ("origin", "https://127.0.0.1:17890")]));
    }

    #[test]
    fn sec_fetch_site_must_be_same_origin_or_none() {
        assert!(ok("GET", "/api/status", &[("host", H), ("sec-fetch-site", "same-origin")]));
        assert!(ok("GET", "/api/status", &[("host", H), ("sec-fetch-site", "none")]));
        assert!(!ok("GET", "/api/status", &[("host", H), ("sec-fetch-site", "cross-site")]));
        assert!(!ok("GET", "/api/status", &[("host", H), ("sec-fetch-site", "same-site")]));
    }

    #[test]
    fn write_methods_need_json_content_type() {
        assert!(ok("POST", "/api/dsh-xiaoman-cover/learn", &[("host", H), ("content-type", "application/json")]));
        assert!(ok("POST", "/api/dsh-xiaoman-cover/learn", &[("host", H), ("content-type", "application/json; charset=utf-8")]));
        assert!(ok("POST", "/api/dsh-xiaoman-cover/learn", &[("host", H), ("content-type", "Application/JSON")]));
        assert!(ok("post", "/api/dsh-xiaoman-cover/learn", &[("host", H), ("content-type", "application/json")]));
        assert!(!ok("POST", "/api/dsh-xiaoman-cover/learn", &[("host", H), ("content-type", "text/plain")]));
        assert!(!ok("POST", "/api/dsh-xiaoman-cover/learn", &[("host", H)]));
        assert!(!ok("DELETE", "/api/dsh-xiaoman-cover/cache", &[("host", H)]));
    }

    #[test]
    fn quit_is_exempt_from_json_content_type() {
        assert!(ok("POST", "/api/quit", &[("host", H)]));
        assert!(ok("POST", "/api/quit", &[("host", H), ("content-type", "text/plain")]));
    }

    #[test]
    fn port_is_respected() {
        assert!(local_api_allowed("GET", "/api/status", &hs(&[("host", "127.0.0.1:17905")]), 17905));
        assert!(!local_api_allowed("GET", "/api/status", &hs(&[("host", "127.0.0.1:17890")]), 17905));
    }
}

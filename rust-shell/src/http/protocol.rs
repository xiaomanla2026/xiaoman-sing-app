//! HTTP 协议小件：请求头边界、响应写出、JSON 小工具。2026-12-27 从 `shell_http.rs` 原样搬出（06 Step 1）。

use serde_json::json;
use std::io::Write;
use std::net::TcpStream;

/// 请求体上限（原 `shell_http::MAX_BODY`）。
pub(crate) const MAX_BODY: usize = 4 * 1024 * 1024;

/// 请求头结束位置（`\r\n\r\n`）。
pub(crate) fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

pub(crate) fn write_raw(stream: &mut TcpStream, status: u16, reason: &str, extra: &[(String, String)], body: &[u8], head_only: bool) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {} {}\r\n", status, reason);
    for (k, v) in extra {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()
}

pub(crate) fn write_json(stream: &mut TcpStream, status: u16, reason: &str, v: &serde_json::Value, head_only: bool) -> std::io::Result<()> {
    let b = v.to_string();
    write_raw(stream, status, reason, &[("Content-Type".to_string(), "application/json; charset=utf-8".to_string())], b.as_bytes(), head_only)
}

pub(crate) fn write_json_ns(stream: &mut TcpStream, status: u16, reason: &str, v: &serde_json::Value, head_only: bool) -> std::io::Result<()> {
    let s = v.to_string();
    write_raw(
        stream,
        status,
        reason,
        &[("Content-Type".to_string(), "application/json".to_string()), ("Cache-Control".to_string(), "no-store".to_string())],
        s.as_bytes(),
        head_only,
    )
}

pub(crate) fn json_body(body: &[u8]) -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(body).unwrap_or_else(|_| json!({}))
}

#[cfg(test)]
mod tests {
    use super::{find_head_end, json_body, MAX_BODY};

    #[test]
    fn finds_header_terminator_only_when_complete() {
        assert_eq!(find_head_end(b"GET / HTTP/1.1\r\nHost: x\r\n\r\nrest"), Some(23));
        assert_eq!(find_head_end(b"\r\n\r\n"), Some(0));
        assert_eq!(find_head_end(b"GET / HTTP/1.1\r\nHost: x\r\n"), None);
        assert_eq!(find_head_end(b""), None);
    }

    #[test]
    fn json_body_defaults_to_empty_object() {
        assert_eq!(json_body(b"{\"a\":1}")["a"], 1);
        assert_eq!(json_body(b"not json"), serde_json::json!({}));
        assert_eq!(json_body(b""), serde_json::json!({}));
    }

    #[test]
    fn body_limit_is_4mb() {
        assert_eq!(MAX_BODY, 4 * 1024 * 1024);
    }
}

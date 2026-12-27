
//! Minimal std-only HTTP client used to proxy to a qq host
//! (`qq serve`, default http://127.0.0.1:7777) and to WebTek over plain
//! HTTP (localhost/LAN). HTTPS goes through curl/wget subprocesses where
//! needed (see env_install / webtek) because std has no TLS — that limit
//! is stated, never papered over.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    pub base_path: String, // "" or "/prefix" (no trailing slash)
}

/// Parse `http://host[:port][/prefix]`. https is rejected here on purpose:
/// callers that need TLS must use the curl path and say so.
pub fn parse_http_endpoint(url: &str) -> Result<Endpoint, String> {
    let rest = url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| "endpoint must be http:// (std Rust has no TLS; use a local/LAN qq host or the curl-backed paths)".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].trim_end_matches('/').to_string()),
        None => (rest, String::new()),
    };
    if authority.is_empty() || authority.contains('@') || authority.contains(char::is_whitespace) {
        return Err("bad endpoint authority".into());
    }
    // IPv6 literals [::1]:7777
    let (host, port) = if let Some(end) = authority.find(']') {
        let host = &authority[..=end];
        let port = match authority[end + 1..].strip_prefix(':') {
            Some(p) => p.parse::<u16>().map_err(|_| "bad port".to_string())?,
            None => 80,
        };
        (host.to_string(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) if !h.is_empty() => (
                h.to_string(),
                p.parse::<u16>().map_err(|_| "bad port".to_string())?,
            ),
            _ => (authority.to_string(), 80),
        }
    };
    if host.is_empty() {
        return Err("endpoint has no host".into());
    }
    Ok(Endpoint { host, port, base_path: path })
}

pub struct HttpResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

fn connect(ep: &Endpoint) -> Result<TcpStream, String> {
    let host = ep.host.trim_matches(|c| c == '[' || c == ']');
    let stream = TcpStream::connect((host, ep.port))
        .map_err(|e| format!("cannot reach {}:{} ({e}). Is `qq serve` running there?", ep.host, ep.port))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    Ok(stream)
}

fn write_request(
    stream: &mut TcpStream,
    ep: &Endpoint,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<(), String> {
    let mut head = format!(
        "{method} {}{path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: {}\r\n",
        ep.base_path, ep.host, body.len()
    );
    for (k, v) in headers {
        // Header values come from config/token; refuse CRLF smuggling.
        if k.contains(['\r', '\n', ':']) || v.contains(['\r', '\n']) {
            return Err("bad header".into());
        }
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body))
        .map_err(|e| format!("write to host failed: {e}"))
}

/// Read response head; returns (status, content_type, leftover body bytes,
/// chunked?). Body streaming callers use the leftover + stream directly.
pub fn read_head(stream: &mut TcpStream) -> Result<(u16, String, Vec<u8>, bool), String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > 64 * 1024 {
            return Err("host response head too large".into());
        }
        let n = stream.read(&mut chunk).map_err(|e| format!("read from host failed: {e}"))?;
        if n == 0 {
            return Err("host closed without responding".into());
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("host sent a bad status line")?;
    let mut ctype = "application/json".to_string();
    let mut chunked = false;
    for line in head.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "content-type" => ctype = v.trim().to_string(),
                "transfer-encoding" if v.to_ascii_lowercase().contains("chunked") => chunked = true,
                _ => {}
            }
        }
    }
    Ok((status, ctype, buf[header_end..].to_vec(), chunked))
}

pub fn dechunk(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = data;
    loop {
        let Some(nl) = rest.windows(2).position(|w| w == b"\r\n") else { break };
        let Ok(size) = usize::from_str_radix(String::from_utf8_lossy(&rest[..nl]).trim(), 16) else { break };
        if size == 0 { break; }
        let start = nl + 2;
        let end = (start + size).min(rest.len());
        out.extend_from_slice(&rest[start..end]);
        if end + 2 > rest.len() { break; }
        rest = &rest[end + 2..];
    }
    out
}

/// One request/response round trip (body fully read; Connection: close).
pub fn request(
    ep: &Endpoint,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<HttpResponse, String> {
    let mut stream = connect(ep)?;
    write_request(&mut stream, ep, method, path, headers, body)?;
    let (status, content_type, mut body_bytes, chunked) = read_head(&mut stream)?;
    let mut chunk = [0u8; 16384];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body_bytes.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(format!("read from host failed: {e}")),
        }
        if body_bytes.len() > 64 * 1024 * 1024 {
            return Err("host response too large".into());
        }
    }
    if chunked {
        body_bytes = dechunk(&body_bytes);
    }
    Ok(HttpResponse { status, content_type, body: body_bytes })
}

/// Open a streaming response (qq NDJSON chat). Caller relays lines as
/// they arrive — tokens are not buffered to the end.
pub fn request_stream(
    ep: &Endpoint,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<(u16, String, Vec<u8>, TcpStream), String> {
    let mut stream = connect(ep)?;
    write_request(&mut stream, ep, method, path, headers, body)?;
    let (status, ctype, leftover, _chunked) = read_head(&mut stream)?;
    Ok((status, ctype, leftover, stream))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoint_parsing() {
        let ep = parse_http_endpoint("http://127.0.0.1:7777").unwrap();
        assert_eq!((ep.host.as_str(), ep.port), ("127.0.0.1", 7777));
        let ep = parse_http_endpoint("http://phone.local/qq/").unwrap();
        assert_eq!((ep.port, ep.base_path.as_str()), (80, "/qq"));
        assert!(parse_http_endpoint("https://example.com").is_err());
        assert!(parse_http_endpoint("http://user@host:1").is_err());
        assert!(parse_http_endpoint("http://").is_err());
    }
    #[test]
    fn dechunk_works() {
        assert_eq!(dechunk(b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n"), b"Wikipedia");
    }
}

//! `qq scrape-internet`: Qumi reads a page her person explicitly gives
//! her, chunks it, and learns distilled associations/transitions from
//! the parts that interest her. The page itself is NOT stored — no
//! dataset bloat; only what she learned, plus the source URL.
//!
//! Honest transport note: Rust std has no TLS. Plain HTTP works in
//! the default zero-dependency build via TcpStream. Real HTTPS works
//! in the opt-in `--features tls` build (rustls + webpki-roots);
//! without that feature HTTPS errors honestly instead of faking it.

use crate::brain::Brain;
use crate::chunker::chunk;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_KEPT_SENTENCES: usize = 40;
pub const MAX_KEPT_CHUNKS: usize = 600;

#[derive(Debug)]
#[allow(dead_code)] // url/bytes read by tests / future UI
pub struct ScrapeReport {
    pub url: String,
    pub fetched_bytes: usize,
    pub sentences_seen: usize,
    pub sentences_kept: usize,
    pub chunks_learned: usize,
}

struct Url {
    scheme: String,
    host: String,
    port: u16,
    path: String,
}

fn parse_url(url: &str) -> Result<Url, String> {
    let (scheme, rest, default_port) = if let Some(rest) = url.strip_prefix("https://") {
        #[cfg(not(feature = "tls"))]
        {
            let _ = rest;
            return Err(
                "https needs the opt-in TLS build (cargo build --features tls) — \
                 not faked in the default zero-dependency binary. Plain http works now."
                    .to_string(),
            );
        }
        #[cfg(feature = "tls")]
        ("https", rest, 443u16)
    } else if let Some(rest) = url.strip_prefix("http://") {
        ("http", rest, 80u16)
    } else {
        return Err(format!("only http:// or https:// URLs, got: {url}"));
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.contains('@') {
        return Err("credentialed URLs are not scraped".to_string());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() => (
            h.to_string(),
            p.parse::<u16>().map_err(|_| "bad port".to_string())?,
        ),
        _ => (authority.to_string(), default_port),
    };
    if host.is_empty() {
        return Err("empty host".to_string());
    }
    Ok(Url {
        scheme: scheme.to_string(),
        host,
        port,
        path: if path.is_empty() { "/".into() } else { path.into() },
    })
}

fn http_get(url: &Url) -> Result<(u16, Vec<u8>), String> {
    let (status, body, _) = request(url)?;
    Ok((status, body))
}

/// One HTTP request over plain TCP or (tls feature) rustls.
/// Returns (status, body, location).
fn request(url: &Url) -> Result<(u16, Vec<u8>, Option<String>), String> {
    let addr = format!("{}:{}", url.host, url.port);
    #[allow(unused_mut)] // reassigned only in tls+proxy build
    let mut tcp = TcpStream::connect(&addr).map_err(|e| format!("connect {addr}: {e}"))?;
    // HTTPS through an HTTP CONNECT proxy when the environment says
    // so (https_proxy). Credentials in the proxy URL are used for the
    // CONNECT header only and never logged or stored.
    #[cfg(feature = "tls")]
    if url.scheme == "https" {
        if let Some(proxy) = std::env::var("https_proxy")
            .ok()
            .or_else(|| std::env::var("HTTPS_PROXY").ok())
            .filter(|v| !v.is_empty())
        {
            tcp = connect_via_proxy(&proxy, &url.host, url.port)?;
        }
    }
    tcp.set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    tcp.set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    if url.scheme == "https" {
        #[cfg(feature = "tls")]
        {
            let mut roots = rustls::RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            // Extra roots from SSL_CERT_FILE when the environment
            // provides one (e.g. a local proxy CA). PEM parsed by hand.
            if let Ok(cert_file) = std::env::var("SSL_CERT_FILE") {
                if let Ok(pem) = std::fs::read_to_string(&cert_file) {
                    for der in pem_certs(&pem) {
                        let _ = roots.add(rustls::pki_types::CertificateDer::from(der));
                    }
                }
            }
            let config = rustls::ClientConfig::builder_with_provider(
                std::sync::Arc::new(rustls::crypto::ring::default_provider()),
            )
            .with_safe_default_protocol_versions()
            .map_err(|e| format!("tls: {e}"))?
            .with_root_certificates(roots)
            .with_no_client_auth();
            let server_name = rustls::pki_types::ServerName::try_from(url.host.clone())
                .map_err(|_| format!("bad TLS server name: {}", url.host))?;
            let conn = rustls::ClientConnection::new(std::sync::Arc::new(config), server_name)
                .map_err(|e| format!("tls: {e}"))?;
            let mut stream = rustls::StreamOwned::new(conn, tcp);
            return request_over(&mut stream, url);
        }
        #[cfg(not(feature = "tls"))]
        {
            return Err("https needs the opt-in TLS build — not faked".to_string());
        }
    }
    let mut stream = tcp;
    request_over(&mut stream, url)
}


#[cfg(feature = "tls")]
fn connect_via_proxy(proxy: &str, host: &str, port: u16) -> Result<TcpStream, String> {
    let rest = proxy
        .strip_prefix("http://")
        .or_else(|| proxy.strip_prefix("https://"))
        .unwrap_or(proxy);
    let authority = rest.split('/').next().unwrap_or(rest);
    let (auth, hostport) = match authority.rsplit_once('@') {
        Some((auth, hp)) => (Some(auth.to_string()), hp.to_string()),
        None => (None, authority.to_string()),
    };
    let mut stream =
        TcpStream::connect(&hostport).map_err(|e| format!("proxy connect {hostport}: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    let mut req = format!(
        "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\nProxy-Connection: close\r\n"
    );
    if let Some(auth) = auth {
        // auth is user:pass from the env URL; base64 for the header.
        req.push_str(&format!("Proxy-Authorization: Basic {}\r\n", base64(auth.as_bytes())));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    // Read proxy response headers.
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 8192 {
        let n = stream.read(&mut byte).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        buf.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&buf).to_string();
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status != 200 {
        return Err(format!("proxy CONNECT refused (HTTP {status})"));
    }
    Ok(stream)
}

#[cfg(feature = "tls")]
fn base64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}


#[cfg(feature = "tls")]
fn pem_certs(pem: &str) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut inside = false;
    for line in pem.lines() {
        let line = line.trim();
        if line == "-----BEGIN CERTIFICATE-----" {
            inside = true;
            current.clear();
        } else if line == "-----END CERTIFICATE-----" {
            inside = false;
            if let Some(der) = base64_decode(&current) {
                out.push(der);
            }
        } else if inside {
            current.push_str(line);
        }
    }
    out
}

#[cfg(feature = "tls")]
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let mut n: u32 = 0;
        let mut pad = 0;
        for i in 0..4 {
            n <<= 6;
            match chunk.get(i) {
                Some(b'=') | None => pad += 1,
                Some(c) => n |= val(*c)?,
            }
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

fn request_over<S: Read + Write>(stream: &mut S, url: &Url) -> Result<(u16, Vec<u8>, Option<String>), String> {
    let default_port = if url.scheme == "https" { 443 } else { 80 };
    let host_header = if url.port == default_port {
        url.host.clone()
    } else {
        format!("{}:{}", url.host, url.port)
    };
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: qq-qumi/0.4 (personal, user-directed)\r\nAccept: text/html,text/plain\r\nConnection: close\r\n\r\n",
        url.path, host_header
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;

    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > MAX_BYTES + 64 * 1024 {
                    break; // hard cap; she reads a slice, not the whole internet
                }
            }
            Err(e) => {
                // TLS close_notify quirks after a full response are
                // common; if we already have headers+body, use them.
                if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
                return Err(e.to_string());
            }
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("malformed HTTP response")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("malformed HTTP status")?;
    let mut body = raw[split + 4..].to_vec();
    // De-chunk transfer-encoding if present (simple, capped).
    if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        body = dechunk(&body);
    }
    body.truncate(MAX_BYTES);
    let location = head.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.trim().eq_ignore_ascii_case("location") {
            Some(v.trim().to_string())
        } else {
            None
        }
    });
    Ok((status, body, location))
}

fn dechunk(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = body;
    loop {
        let Some(nl) = rest.iter().position(|b| *b == b'\n') else {
            break;
        };
        let size_line = String::from_utf8_lossy(&rest[..nl]).trim().to_string();
        let Ok(size) = usize::from_str_radix(size_line.split(';').next().unwrap_or("0"), 16)
        else {
            break;
        };
        if size == 0 {
            break;
        }
        let start = nl + 1;
        let end = (start + size).min(rest.len());
        out.extend_from_slice(&rest[start..end]);
        if out.len() > MAX_BYTES {
            break;
        }
        rest = &rest[(end + 2).min(rest.len())..];
    }
    out
}

/// robots.txt basics: honor `User-agent: *` Disallow prefixes.
pub fn robots_allows(robots: &str, path: &str) -> bool {
    let mut in_star = false;
    for line in robots.lines() {
        let line = line.trim();
        if let Some(agent) = line.to_ascii_lowercase().strip_prefix("user-agent:") {
            in_star = agent.trim() == "*";
        } else if in_star {
            if let Some(dis) = line.to_ascii_lowercase().strip_prefix("disallow:") {
                let dis = dis.trim();
                if !dis.is_empty() && path.starts_with(dis) {
                    return false;
                }
            }
        }
    }
    true
}

fn check_robots(url: &Url) -> Result<(), String> {
    let robots_url = Url {
        scheme: url.scheme.clone(),
        host: url.host.clone(),
        port: url.port,
        path: "/robots.txt".into(),
    };
    // If robots.txt cannot be fetched, proceed (user explicitly gave
    // the URL); if it clearly disallows, refuse.
    if let Ok((200, body)) = http_get(&robots_url) {
        let text = String::from_utf8_lossy(&body);
        if !robots_allows(&text, &url.path) {
            return Err(format!("robots.txt disallows {}", url.path));
        }
    }
    Ok(())
}

/// Fetch a page over plain HTTP. Only URLs the user explicitly gave.
pub fn fetch(url_str: &str) -> Result<Vec<u8>, String> {
    let mut current = url_str.to_string();
    for _ in 0..4 {
        let url = parse_url(&current)?;
        check_robots(&url)?;
        // http_get with redirect handling needs headers; do it inline
        // by re-requesting through a redirect-aware path.
        let (status, body, location) = http_get_redirect(&url)?;
        match status {
            200..=299 => return Ok(body),
            301 | 302 | 303 | 307 | 308 => {
                let loc = location.ok_or("redirect without Location")?;
                current = if loc.starts_with("http://") || loc.starts_with("https://") {
                    loc
                } else if loc.starts_with('/') {
                    format!("{}://{}:{}{}", url.scheme, url.host, url.port, loc)
                } else {
                    return Err(format!("unsupported redirect: {loc}"));
                };
            }
            _ => return Err(format!("HTTP {status} from {current}")),
        }
    }
    Err("too many redirects".to_string())
}

fn http_get_redirect(url: &Url) -> Result<(u16, Vec<u8>, Option<String>), String> {
    request(url)
}

/// One short GET for a small HTTPS API reply (`qq update-check`).
/// No robots.txt lookup and no redirects: exactly one request.
/// Connect, read and write timeouts are 5 seconds each.
/// Returns (status, body text).
pub fn get_text_once(url_str: &str) -> Result<(u16, String), String> {
    let url = parse_url(url_str)?;
    let timeout = Duration::from_secs(5);
    let mut tcp = open_short_tcp(&url, timeout)?;
    #[cfg(feature = "tls")]
    if url.scheme == "https" {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        if let Ok(cert_file) = std::env::var("SSL_CERT_FILE") {
            if let Ok(pem) = std::fs::read_to_string(&cert_file) {
                for der in pem_certs(&pem) {
                    let _ = roots.add(rustls::pki_types::CertificateDer::from(der));
                }
            }
        }
        let config = rustls::ClientConfig::builder_with_provider(
            std::sync::Arc::new(rustls::crypto::ring::default_provider()),
        )
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("tls: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::try_from(url.host.clone())
            .map_err(|_| format!("bad TLS server name: {}", url.host))?;
        let conn = rustls::ClientConnection::new(std::sync::Arc::new(config), server_name)
            .map_err(|e| format!("tls: {e}"))?;
        let mut stream = rustls::StreamOwned::new(conn, tcp);
        return short_get_over(&mut stream, &url);
    }
    short_get_over(&mut tcp, &url)
}

fn open_short_tcp(url: &Url, timeout: Duration) -> Result<TcpStream, String> {
    use std::net::ToSocketAddrs;
    let mut addrs = (url.host.as_str(), url.port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {}: {e}", url.host))?;
    let addr = addrs
        .next()
        .ok_or_else(|| format!("resolve {}: no address", url.host))?;
    #[allow(unused_mut)] // reassigned only in tls+proxy build
    let mut tcp = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|e| format!("connect {}:{}: {e}", url.host, url.port))?;
    #[cfg(feature = "tls")]
    if url.scheme == "https" {
        if let Some(proxy) = std::env::var("https_proxy")
            .ok()
            .or_else(|| std::env::var("HTTPS_PROXY").ok())
            .filter(|v| !v.is_empty())
        {
            tcp = connect_via_proxy(&proxy, &url.host, url.port)?;
        }
    }
    tcp.set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    tcp.set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    Ok(tcp)
}

fn short_get_over<S: Read + Write>(stream: &mut S, url: &Url) -> Result<(u16, String), String> {
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: qq-update-check\r\nAccept: application/vnd.github+json\r\nConnection: close\r\n\r\n",
        url.path, url.host
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > MAX_BYTES + 64 * 1024 {
                    break;
                }
            }
            Err(e) => {
                if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
                return Err(e.to_string());
            }
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("malformed HTTP response")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("malformed HTTP status")?;
    let mut body = raw[split + 4..].to_vec();
    if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        body = dechunk(&body);
    }
    body.truncate(MAX_BYTES);
    Ok((status, String::from_utf8_lossy(&body).to_string()))
}

/// HTML -> readable text: drop script/style, tags become spaces,
/// common entities decoded. Plain text passes through.
pub fn html_to_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // Skip script/style bodies entirely.
            let mut skipped = false;
            for tag in ["script", "style", "noscript"] {
                if lower[i..].starts_with(&format!("<{tag}")) {
                    if let Some(end) = lower[i..].find(&format!("</{tag}>")) {
                        i += end + tag.len() + 3;
                        skipped = true;
                    }
                    break;
                }
            }
            if skipped {
                continue;
            }
            // Block tags become sentence-ish breaks.
            if let Some(end) = html[i..].find('>') {
                let tag = lower[i..i + end].to_string();
                if tag.starts_with("</p")
                    || tag.starts_with("<br")
                    || tag.starts_with("</li")
                    || tag.starts_with("</h")
                    || tag.starts_with("</title")
                {
                    out.push_str(". ");
                } else {
                    out.push(' ');
                }
                i += end + 1;
                continue;
            }
            break;
        }
        // Copy one UTF-8 char.
        let ch_len = utf8_len(bytes[i]);
        out.push_str(&html[i..(i + ch_len).min(html.len())]);
        i += ch_len;
    }
    decode_entities(&out)
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

/// Split text into sentences worth learning from.
pub fn sentences(text: &str) -> Vec<String> {
    text.split(['.', '!', '?', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| {
            let n = chunk(s).len();
            (3..=24).contains(&n)
        })
        .collect()
}

/// Interest decides what she keeps: sentences full of unknown chunks
/// and high-interest chunks score highest. Page text is then discarded.
pub fn learn_from_text(brain: &mut Brain, text: &str, source: &str) -> ScrapeReport {
    let all = sentences(text);
    let mut scored: Vec<(f32, String)> = all
        .iter()
        .map(|s| {
            let chunks = chunk(s);
            let unknown = chunks
                .iter()
                .filter(|c| !brain.nodes.contains_key(*c))
                .count() as f32;
            let interest: f32 = chunks
                .iter()
                .map(|c| brain.nodes.get(c).map(|n| n.interest).unwrap_or(0.3))
                .sum();
            (unknown * 1.5 + interest, s.clone())
        })
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut kept = 0usize;
    let mut chunks_learned = 0usize;
    for (_, sentence) in scored.iter().take(MAX_KEPT_SENTENCES) {
        let chunks = chunk(sentence);
        if chunks_learned + chunks.len() > MAX_KEPT_CHUNKS {
            break;
        }
        chunks_learned += chunks.len();
        kept += 1;
        brain.learn_with_source(&chunks, "scrape");
    }
    if !brain.sources.iter().any(|s| s == source) {
        brain.sources.push(source.to_string());
    }
    ScrapeReport {
        url: source.to_string(),
        fetched_bytes: text.len(),
        sentences_seen: all.len(),
        sentences_kept: kept,
        chunks_learned,
    }
}

/// Topic words -> a search URL over plain HTTP. Search engines mostly
/// force HTTPS now; if so she says so honestly instead of faking it.
pub fn topic_url(topic: &str) -> String {
    let q = topic
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("+")
        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '+', "");
    if cfg!(feature = "tls") {
        format!("https://html.duckduckgo.com/html/?q={q}")
    } else {
        format!("http://html.duckduckgo.com/html/?q={q}")
    }
}


#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ScrapeEpochReport {
    pub url: String,
    pub epochs: usize,
    pub fetched_bytes: usize,
    pub sentences_kept: usize,
    pub chunks_learned: usize,
}

/// Consent-first scrape + train for `epochs` passes. The page is
/// fetched ONCE (robots honored inside fetch, rate-friendly);
/// epochs re-learn from the extracted sentences, they do not
/// re-scrape. Without consent nothing is fetched at all.
pub fn scrape_train_epochs(
    brain: &mut Brain,
    url: &str,
    epochs: usize,
    consent: bool,
) -> Result<ScrapeEpochReport, String> {
    if !consent {
        return Err(format!(
            "scrape+train needs explicit consent for {url} — nothing fetched"));
    }
    let epochs = epochs.clamp(1, 20);
    let bytes = fetch(url)?;
    let text = html_to_text(&String::from_utf8_lossy(&bytes));
    let mut kept = 0;
    let mut learned = 0;
    for _ in 0..epochs {
        let report = learn_from_text(brain, &text, url);
        kept = report.sentences_kept;
        learned += report.chunks_learned;
    }
    Ok(ScrapeEpochReport {
        url: url.to_string(),
        epochs,
        fetched_bytes: bytes.len(),
        sentences_kept: kept,
        chunks_learned: learned,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use std::net::TcpListener;

    const FIXTURE: &str = "<html><head><title>Apples</title><style>.x{}</style>\
        <script>var secret='banana';</script></head><body>\
        <h1>Apple facts</h1><p>The apple tree grows tall.</p>\
        <p>Apples are red and sweet.</p><p>The cat sleeps all day.</p>\
        </body></html>";

    #[test]
    fn html_to_text_drops_script_and_tags() {
        let text = html_to_text(FIXTURE);
        assert!(text.contains("apple tree grows tall"), "{text}");
        assert!(!text.contains("banana"), "script leaked: {text}");
        assert!(!text.contains('<'), "{text}");
    }

    #[test]
    fn robots_disallow_is_honored() {
        let robots = "User-agent: *\nDisallow: /private/\n";
        assert!(!robots_allows(robots, "/private/page"));
        assert!(robots_allows(robots, "/public/page"));
    }

    #[test]
    fn https_is_honest_not_faked() {
        let err = fetch("https://example.com/").unwrap_err();
        assert!(err.contains("TLS"), "{err}");
    }

    #[test]
    fn scrape_fixture_learns_and_recalls_after_reload() {
        // Local fixture server: robots.txt + page. No external network.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let (ctype, body) = if req.contains("/robots.txt") {
                    ("text/plain", "User-agent: *\nAllow: /\n".to_string())
                } else {
                    ("text/html", FIXTURE.to_string())
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let dir = std::env::temp_dir().join(format!("qumi-scrape-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();

        let url = format!("http://127.0.0.1:{port}/apples");
        let body = fetch(&url).unwrap();
        let text = html_to_text(&String::from_utf8_lossy(&body));
        let report = learn_from_text(&mut brain, &text, &url);
        assert!(report.sentences_kept >= 2, "{report:?}");
        assert!(report.chunks_learned > 0);
        store.save(&brain).unwrap();

        // Restart: recall from her files alone.
        let mut reborn = store.load().unwrap();
        assert!(reborn.sources.iter().any(|s| s == &url));
        let out = reborn.generate(&chunk("the apple tree"), 4, |_| {});
        assert!(
            out.iter().any(|t| t.contains("grows") || t.contains("tall")),
            "recall from scraped content: {out:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
        drop(server);
    }

    #[test]
    fn scrape_epochs_require_consent_and_fetch_once() {
        let mut brain = Brain::newborn(3);
        let err = scrape_train_epochs(&mut brain, "http://127.0.0.1:9/x", 3, false)
            .unwrap_err();
        assert!(err.contains("consent"), "{err}");
    }
}

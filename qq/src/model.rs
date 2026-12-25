//! Open-weight model scaffolding — HONEST scope.
//!
//! Implemented for real: GGUF header parsing (magic/version/metadata/
//! tensor table), a local model registry under qq.agent/models/,
//! HuggingFace repo validation + resolve URLs, streaming download
//! (plain HTTP always; HTTPS in the opt-in `tls` build), and chunked
//! compress/decompress (.quChunk) so a big file can be stored in
//! independently-decompressible chunks.
//!
//! NOT implemented: llama-style inference. qq does not generate
//! replies from a GGUF model and never fakes that it does. Her own
//! learned-association brain remains the thing that talks.

use crate::agent::{agent_dir, sanitize_name};
use crate::store::Store;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const INFERENCE_NOTE: &str =
    "full llama/GGUF inference is NOT implemented in qq yet — models can be pulled, inspected, and chunk-compressed, but Qumi does not generate replies from them (no fake replies)";

// ---- GGUF header parser ----

#[derive(Debug, Clone, PartialEq)]
pub struct GgufTensor {
    pub name: String,
    pub dims: Vec<u64>,
    pub ggml_type: u32,
    pub offset: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GgufHeader {
    pub version: u32,
    pub tensor_count: u64,
    pub metadata: Vec<(String, String)>,
    pub tensors: Vec<GgufTensor>,
    /// Bytes consumed by the header (tensor data starts after
    /// alignment padding; alignment from general.alignment, def 32).
    pub header_bytes: usize,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.data.len() {
            return Err(format!("gguf truncated at byte {}", self.pos));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> { Ok(self.take(1)?[0]) }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, String> {
        let len = self.u64()?;
        if len > 1_048_576 {
            return Err(format!("gguf string too long ({len})"));
        }
        let bytes = self.take(len as usize)?;
        Ok(String::from_utf8_lossy(bytes).to_string())
    }
    fn value(&mut self, value_type: u32, depth: usize) -> Result<String, String> {
        if depth > 4 {
            return Err("gguf metadata nested too deep".into());
        }
        Ok(match value_type {
            0 => self.u8()?.to_string(),
            1 => (self.u8()? as i8).to_string(),
            2 => self.u16()?.to_string(),
            3 => (self.u16()? as i16).to_string(),
            4 => self.u32()?.to_string(),
            5 => (self.u32()? as i32).to_string(),
            6 => f32::from_bits(self.u32()?).to_string(),
            7 => (self.u8()? != 0).to_string(),
            8 => self.string()?,
            9 => {
                let elem_type = self.u32()?;
                let count = self.u64()?;
                if count > 1_000_000 {
                    return Err(format!("gguf array too long ({count})"));
                }
                let mut items = Vec::new();
                for i in 0..count {
                    let v = self.value(elem_type, depth + 1)?;
                    if i < 8 {
                        items.push(v);
                    }
                }
                if count > 8 {
                    format!("[{} items: {}, …]", count, items.join(", "))
                } else {
                    format!("[{}]", items.join(", "))
                }
            }
            10 => self.u64()?.to_string(),
            11 => (self.u64()? as i64).to_string(),
            12 => f64::from_bits(self.u64()?).to_string(),
            other => return Err(format!("gguf unknown metadata value type {other}")),
        })
    }
}

/// Parse a GGUF header from the first bytes of a file. Bounded:
/// absurd counts/lengths are rejected instead of allocating wildly.
pub fn parse_gguf_header(data: &[u8]) -> Result<GgufHeader, String> {
    let mut r = Reader { data, pos: 0 };
    let magic = r.take(4)?;
    if magic != b"GGUF" {
        return Err("not a GGUF file (bad magic)".into());
    }
    let version = r.u32()?;
    if !(1..=3).contains(&version) {
        return Err(format!("unsupported GGUF version {version}"));
    }
    let tensor_count = r.u64()?;
    let kv_count = r.u64()?;
    if tensor_count > 100_000 || kv_count > 100_000 {
        return Err("gguf counts absurd — refusing".into());
    }
    let mut metadata = Vec::new();
    for _ in 0..kv_count {
        let key = r.string()?;
        let value_type = r.u32()?;
        let value = r.value(value_type, 0)?;
        metadata.push((key, value));
    }
    let mut tensors = Vec::new();
    for _ in 0..tensor_count {
        let name = r.string()?;
        let n_dims = r.u32()?;
        if n_dims > 8 {
            return Err(format!("gguf tensor {name} has {n_dims} dims"));
        }
        let mut dims = Vec::new();
        for _ in 0..n_dims {
            dims.push(r.u64()?);
        }
        let ggml_type = r.u32()?;
        let offset = r.u64()?;
        tensors.push(GgufTensor { name, dims, ggml_type, offset });
    }
    Ok(GgufHeader {
        version,
        tensor_count,
        metadata,
        tensors,
        header_bytes: r.pos,
    })
}

/// Read only the header region of a GGUF file (first 16 MiB max —
/// metadata/tensor tables live there; weights are never loaded).
pub fn inspect_gguf_file(path: &Path) -> Result<GgufHeader, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 16 * 1024 * 1024];
    let mut filled = 0usize;
    loop {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => {
                filled += n;
                if filled == buf.len() {
                    break;
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    buf.truncate(filled);
    parse_gguf_header(&buf)
}

pub fn gguf_summary(header: &GgufHeader) -> String {
    let mut out = format!(
        "GGUF v{} · {} tensors · {} metadata entries · header {} bytes\n",
        header.version,
        header.tensor_count,
        header.metadata.len(),
        header.header_bytes
    );
    for (k, v) in header.metadata.iter().take(24) {
        let v: String = v.chars().take(120).collect();
        out.push_str(&format!("  {k} = {v}\n"));
    }
    for t in header.tensors.iter().take(12) {
        out.push_str(&format!(
            "  tensor {} dims={:?} type={} offset={}\n",
            t.name, t.dims, t.ggml_type, t.offset
        ));
    }
    if header.tensors.len() > 12 {
        out.push_str(&format!("  … {} more tensors\n", header.tensors.len() - 12));
    }
    out.push_str(&format!("note: {INFERENCE_NOTE}\n"));
    out
}

/// Build a minimal synthetic GGUF (tests + `qq model demo-file`).
pub fn synthetic_gguf() -> Vec<u8> {
    fn s(out: &mut Vec<u8>, text: &str) {
        out.extend_from_slice(&(text.len() as u64).to_le_bytes());
        out.extend_from_slice(text.as_bytes());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"GGUF");
    out.extend_from_slice(&3u32.to_le_bytes()); // version
    out.extend_from_slice(&2u64.to_le_bytes()); // tensors
    out.extend_from_slice(&3u64.to_le_bytes()); // kv
    s(&mut out, "general.architecture");
    out.extend_from_slice(&8u32.to_le_bytes());
    s(&mut out, "llama");
    s(&mut out, "general.alignment");
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    s(&mut out, "llama.context_length");
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&4096u32.to_le_bytes());
    for (name, dims, ty, off) in [
        ("token_embd.weight", vec![64u64, 128], 0u32, 0u64),
        ("output.weight", vec![64u64, 128], 1u32, 32768u64),
    ] {
        s(&mut out, name);
        out.extend_from_slice(&(dims.len() as u32).to_le_bytes());
        for d in dims {
            out.extend_from_slice(&d.to_le_bytes());
        }
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&off.to_le_bytes());
    }
    out
}

// ---- chunk compress/decompress (.quChunk) ----
//
// Format: magic "QQCK", version u8=1, chunk_size u32 LE, then per
// chunk: orig_len u32, stored_len u32, method u8 (0 stored, 1 RLE).
// RLE payload is (run_count u8 1..=255, byte) pairs. Each chunk
// decompresses independently — quick chunk in/out, per the plan.
// RLE only wins on repetitive data (honest: real GGUF weights barely
// shrink); stored fallback means output is never much bigger.

const CHUNK_MAGIC: &[u8; 4] = b"QQCK";

fn rle_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let byte = data[i];
        let mut run = 1usize;
        while i + run < data.len() && data[i + run] == byte && run < 255 {
            run += 1;
        }
        out.push(run as u8);
        out.push(byte);
        i += run;
    }
    out
}

fn rle_decode(data: &[u8], expected: usize) -> Result<Vec<u8>, String> {
    if data.len() % 2 != 0 {
        return Err("corrupt RLE chunk (odd length)".into());
    }
    let mut out = Vec::with_capacity(expected);
    for pair in data.chunks_exact(2) {
        if pair[0] == 0 {
            return Err("corrupt RLE chunk (zero run)".into());
        }
        out.extend(std::iter::repeat(pair[1]).take(pair[0] as usize));
        if out.len() > expected {
            return Err("corrupt RLE chunk (overruns original size)".into());
        }
    }
    if out.len() != expected {
        return Err("corrupt RLE chunk (size mismatch)".into());
    }
    Ok(out)
}

#[derive(Debug, PartialEq)]
pub struct ChunkReport {
    pub original_bytes: u64,
    pub stored_bytes: u64,
    pub chunks: usize,
}

pub fn compress_file(input: &Path, output: &Path, chunk_size: usize) -> Result<ChunkReport, String> {
    let chunk_size = chunk_size.clamp(4096, 64 * 1024 * 1024);
    let mut src = std::fs::File::open(input).map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut dst = std::fs::File::create(output).map_err(|e| e.to_string())?;
    dst.write_all(CHUNK_MAGIC).map_err(|e| e.to_string())?;
    dst.write_all(&[1u8]).map_err(|e| e.to_string())?;
    dst.write_all(&(chunk_size as u32).to_le_bytes()).map_err(|e| e.to_string())?;
    let mut report = ChunkReport { original_bytes: 0, stored_bytes: 9, chunks: 0 };
    let mut buf = vec![0u8; chunk_size];
    loop {
        let mut filled = 0usize;
        while filled < chunk_size {
            match src.read(&mut buf[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) => return Err(e.to_string()),
            }
        }
        if filled == 0 {
            break;
        }
        let data = &buf[..filled];
        let rle = rle_encode(data);
        let (method, payload): (u8, &[u8]) =
            if rle.len() < data.len() { (1, &rle) } else { (0, data) };
        dst.write_all(&(filled as u32).to_le_bytes()).map_err(|e| e.to_string())?;
        dst.write_all(&(payload.len() as u32).to_le_bytes()).map_err(|e| e.to_string())?;
        dst.write_all(&[method]).map_err(|e| e.to_string())?;
        dst.write_all(payload).map_err(|e| e.to_string())?;
        report.original_bytes += filled as u64;
        report.stored_bytes += 9 + payload.len() as u64;
        report.chunks += 1;
        if filled < chunk_size {
            break;
        }
    }
    Ok(report)
}

pub fn decompress_file(input: &Path, output: &Path) -> Result<ChunkReport, String> {
    let mut src = std::fs::File::open(input).map_err(|e| e.to_string())?;
    let mut head = [0u8; 9];
    src.read_exact(&mut head).map_err(|_| "not a .quChunk file (too short)".to_string())?;
    if &head[..4] != CHUNK_MAGIC || head[4] != 1 {
        return Err("not a .quChunk v1 file".into());
    }
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut dst = std::fs::File::create(output).map_err(|e| e.to_string())?;
    let mut report = ChunkReport { original_bytes: 0, stored_bytes: 9, chunks: 0 };
    loop {
        let mut meta = [0u8; 9];
        match src.read_exact(&mut meta) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        }
        let orig_len = u32::from_le_bytes(meta[0..4].try_into().unwrap()) as usize;
        let stored_len = u32::from_le_bytes(meta[4..8].try_into().unwrap()) as usize;
        let method = meta[8];
        if orig_len > 64 * 1024 * 1024 || stored_len > 64 * 1024 * 1024 {
            return Err("corrupt .quChunk (chunk too large)".into());
        }
        let mut payload = vec![0u8; stored_len];
        src.read_exact(&mut payload).map_err(|e| e.to_string())?;
        let data = match method {
            0 => {
                if payload.len() != orig_len {
                    return Err("corrupt .quChunk (stored size mismatch)".into());
                }
                payload
            }
            1 => rle_decode(&payload, orig_len)?,
            other => return Err(format!("corrupt .quChunk (method {other})")),
        };
        dst.write_all(&data).map_err(|e| e.to_string())?;
        report.original_bytes += orig_len as u64;
        report.stored_bytes += 9 + stored_len as u64;
        report.chunks += 1;
    }
    Ok(report)
}

// ---- HuggingFace + registry ----

pub fn validate_hf_repo(repo: &str) -> Result<String, String> {
    let repo = repo.trim().trim_matches('/');
    let parts: Vec<&str> = repo.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|p| {
            p.is_empty()
                || p.len() > 96
                || !p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                || p.starts_with('.')
        })
    {
        return Err(format!("expected HuggingFace repo as owner/name, got: {repo}"));
    }
    Ok(repo.to_string())
}

pub fn hf_api_url(repo: &str) -> String {
    format!("https://huggingface.co/api/models/{repo}")
}
pub fn hf_resolve_url(repo: &str, file: &str) -> String {
    format!("https://huggingface.co/{repo}/resolve/main/{file}")
}

/// Token only from the environment, only if the user supplies one
/// (locked/gated models). Never stored, never printed.
pub fn hf_token_from_env() -> Option<String> {
    std::env::var("HF_TOKEN")
        .ok()
        .or_else(|| std::env::var("QQ_HF_TOKEN").ok())
        .filter(|t| !t.trim().is_empty())
}

pub fn models_dir(store: &Store) -> PathBuf {
    agent_dir(store).join("models")
}

#[derive(Debug, Clone)]
pub struct ModelEntry {
    pub name: String,
    pub source: String,
    pub file: String,
    pub bytes: u64,
    pub compressed: bool,
}

pub fn list_models(store: &Store) -> Vec<ModelEntry> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(models_dir(store)) {
        for entry in rd.flatten() {
            let manifest = entry.path().join("model.txt");
            if let Ok(text) = std::fs::read_to_string(&manifest) {
                let get = |k: &str| {
                    text.lines()
                        .find_map(|l| l.strip_prefix(&format!("{k}=")))
                        .unwrap_or("")
                        .to_string()
                };
                out.push(ModelEntry {
                    name: get("name"),
                    source: get("source"),
                    file: get("file"),
                    bytes: get("bytes").parse().unwrap_or(0),
                    compressed: get("compressed") == "true",
                });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn write_manifest(dir: &Path, entry: &ModelEntry) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join("model.txt"),
        format!(
            "name={}\nsource={}\nfile={}\nbytes={}\ncompressed={}\ninference=not-implemented\n",
            entry.name, entry.source, entry.file, entry.bytes, entry.compressed
        ),
    )
    .map_err(|e| e.to_string())
}

/// Register a local .gguf into qq.agent/models/, optionally
/// chunk-compressed. Copies (never moves/deletes the original).
pub fn add_local_model(store: &Store, path: &Path, compress: bool) -> Result<ModelEntry, String> {
    let header = inspect_gguf_file(path)?;
    let _ = header;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "model".into());
    let name = sanitize_name(&stem);
    let dir = models_dir(store).join(&name);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (file_name, bytes) = if compress {
        let dest = dir.join(format!("{stem}.gguf.quChunk"));
        let report = compress_file(path, &dest, 1024 * 1024)?;
        (dest.file_name().unwrap().to_string_lossy().to_string(), report.stored_bytes)
    } else {
        let dest = dir.join(format!("{stem}.gguf"));
        let bytes = std::fs::copy(path, &dest).map_err(|e| e.to_string())?;
        (dest.file_name().unwrap().to_string_lossy().to_string(), bytes)
    };
    let entry = ModelEntry {
        name,
        source: format!("local:{}", path.display()),
        file: file_name,
        bytes,
        compressed: compress,
    };
    write_manifest(&dir, &entry)?;
    Ok(entry)
}

/// Streaming download to a file (redirects followed, body never held
/// whole in RAM). Plain HTTP always; HTTPS needs the `tls` feature —
/// the default zero-dependency build says so honestly.
pub fn download_to_file(url: &str, dest: &Path, bearer: Option<&str>) -> Result<u64, String> {
    let mut current = url.to_string();
    for _ in 0..6 {
        let (status, location, bytes) = download_once(&current, dest, bearer)?;
        match status {
            200..=299 => return Ok(bytes),
            301 | 302 | 303 | 307 | 308 => {
                let loc = location.ok_or("redirect without Location")?;
                current = if loc.starts_with("http://") || loc.starts_with("https://") {
                    loc
                } else if loc.starts_with('/') {
                    let (scheme_host, _) = current
                        .split_once("://")
                        .map(|(s, rest)| (format!("{s}://{}", rest.split('/').next().unwrap_or("")), ()))
                        .unwrap_or_default();
                    format!("{scheme_host}{loc}")
                } else {
                    return Err(format!("unsupported redirect: {loc}"));
                };
            }
            401 | 403 => {
                return Err(format!(
                    "HTTP {status} — gated/locked model? Supply your own token via HF_TOKEN env (never stored by qq)"
                ))
            }
            other => return Err(format!("HTTP {other} from {current}")),
        }
    }
    Err("too many redirects".into())
}

fn parse_http_url(url: &str) -> Result<(String, String, u16, String), String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("bad URL: {url}"))?;
    if scheme != "http" && scheme != "https" {
        return Err(format!("only http/https URLs, got: {url}"));
    }
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.contains('@') {
        return Err("credentialed URLs are refused".into());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
            (h.to_string(), p.parse::<u16>().map_err(|_| "bad port".to_string())?)
        }
        _ => (authority.to_string(), if scheme == "https" { 443 } else { 80 }),
    };
    Ok((scheme.to_string(), host, port, path.to_string()))
}

fn download_once(
    url: &str,
    dest: &Path,
    bearer: Option<&str>,
) -> Result<(u16, Option<String>, u64), String> {
    let (scheme, host, port, path) = parse_http_url(url)?;
    if scheme == "https" {
        #[cfg(not(feature = "tls"))]
        {
            let _ = (host, port, path, bearer);
            return Err(
                "https download needs the opt-in TLS build (cargo build --features tls) — \
                 not faked in the default zero-dependency binary. Or download the .gguf \
                 yourself and use: qq model add <file.gguf>"
                    .into(),
            );
        }
        #[cfg(feature = "tls")]
        {
            return download_once_tls(&host, port, &path, dest, bearer);
        }
    }
    let mut tcp = std::net::TcpStream::connect((host.as_str(), port))
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .map_err(|e| e.to_string())?;
    stream_http(&mut tcp, &host, port, &path, dest, bearer)
}

fn stream_http<S: Read + Write>(
    stream: &mut S,
    host: &str,
    port: u16,
    path: &str,
    dest: &Path,
    bearer: Option<&str>,
) -> Result<(u16, Option<String>, u64), String> {
    let mut request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUser-Agent: qq-qumi (personal, user-directed)\r\nAccept: */*\r\nConnection: close\r\n"
    );
    if let Some(token) = bearer {
        request.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    // Read headers byte-wise-ish in small chunks until CRLFCRLF.
    let mut head: Vec<u8> = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(0) => return Err("connection closed before headers".into()),
            Ok(_) => {
                head.push(byte[0]);
                if head.len() > 64 * 1024 {
                    return Err("response headers too large".into());
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    let head_text = String::from_utf8_lossy(&head).to_string();
    let status: u16 = head_text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or("bad HTTP status line")?;
    let location = head_text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        if k.trim().eq_ignore_ascii_case("location") {
            Some(v.trim().to_string())
        } else {
            None
        }
    });
    if !(200..300).contains(&status) {
        return Ok((status, location, 0));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dest.with_extension("part");
    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                total += n as u64;
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("download interrupted after {total} bytes: {e}"));
            }
        }
    }
    drop(file);
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())?;
    Ok((status, location, total))
}

#[cfg(feature = "tls")]
fn download_once_tls(
    host: &str,
    port: u16,
    path: &str,
    dest: &Path,
    bearer: Option<&str>,
) -> Result<(u16, Option<String>, u64), String> {
    // Mirrors scrape.rs TLS setup (webpki roots + SSL_CERT_FILE PEM).
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Ok(cert_file) = std::env::var("SSL_CERT_FILE") {
        if let Ok(pem) = std::fs::read_to_string(&cert_file) {
            for der in pem_certs(&pem) {
                let _ = roots.add(rustls::pki_types::CertificateDer::from(der));
            }
        }
    }
    let config = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| format!("tls: {e}"))?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| format!("tls server name: {e}"))?;
    let mut conn = rustls::ClientConnection::new(std::sync::Arc::new(config), server_name)
        .map_err(|e| format!("tls: {e}"))?;
    let mut tcp = std::net::TcpStream::connect((host, port))
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .map_err(|e| e.to_string())?;
    let mut stream = rustls::Stream::new(&mut conn, &mut tcp);
    stream_http(&mut stream, host, port, path, dest, bearer)
}

#[cfg(feature = "tls")]
fn pem_certs(pem: &str) -> Vec<Vec<u8>> {
    // Minimal PEM -> DER (base64) for SSL_CERT_FILE extra roots.
    let mut out = Vec::new();
    let mut current = String::new();
    let mut inside = false;
    for line in pem.lines() {
        if line.contains("BEGIN CERTIFICATE") {
            inside = true;
            current.clear();
        } else if line.contains("END CERTIFICATE") {
            inside = false;
            if let Some(der) = base64_decode(&current) {
                out.push(der);
            }
        } else if inside {
            current.push_str(line.trim());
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
        let mut acc: u32 = 0;
        let mut n = 0;
        for &c in chunk {
            if c == b'=' {
                break;
            }
            acc = (acc << 6) | val(c)?;
            n += 1;
        }
        acc <<= 6 * (4 - n);
        out.push((acc >> 16) as u8);
        if n > 2 {
            out.push((acc >> 8) as u8);
        }
        if n > 3 {
            out.push(acc as u8);
        }
    }
    Some(out)
}

/// Pull a .gguf from HuggingFace into the registry. No token unless
/// the user supplied one via env. Optional chunk-compression after.
pub fn pull_hf_model(
    store: &Store,
    repo: &str,
    file: &str,
    compress: bool,
) -> Result<ModelEntry, String> {
    let repo = validate_hf_repo(repo)?;
    if file.is_empty() || file.contains("..") || file.starts_with('/') {
        return Err("expected a .gguf filename inside the repo".into());
    }
    let name = sanitize_name(&format!("{}-{}", repo.replace('/', "-"), file.trim_end_matches(".gguf")));
    let dir = models_dir(store).join(&name);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(file.rsplit('/').next().unwrap_or(file));
    let url = hf_resolve_url(&repo, file);
    let token = hf_token_from_env();
    let bytes = download_to_file(&url, &dest, token.as_deref())?;
    // Verify it really is GGUF before registering it.
    inspect_gguf_file(&dest)?;
    let (file_name, stored_bytes, compressed) = if compress {
        let packed = dir.join(format!("{}.quChunk", dest.file_name().unwrap().to_string_lossy()));
        let report = compress_file(&dest, &packed, 1024 * 1024)?;
        let _ = std::fs::remove_file(&dest);
        (
            packed.file_name().unwrap().to_string_lossy().to_string(),
            report.stored_bytes,
            true,
        )
    } else {
        (dest.file_name().unwrap().to_string_lossy().to_string(), bytes, false)
    };
    let entry = ModelEntry {
        name,
        source: format!("huggingface:{repo}/{file}"),
        file: file_name,
        bytes: stored_bytes,
        compressed,
    };
    write_manifest(&dir, &entry)?;
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gguf_synthetic_parses() {
        let data = synthetic_gguf();
        let header = parse_gguf_header(&data).unwrap();
        assert_eq!(header.version, 3);
        assert_eq!(header.tensor_count, 2);
        assert!(header
            .metadata
            .iter()
            .any(|(k, v)| k == "general.architecture" && v == "llama"));
        assert_eq!(header.tensors[0].name, "token_embd.weight");
        assert_eq!(header.tensors[0].dims, vec![64, 128]);
        assert!(gguf_summary(&header).contains("NOT implemented"));
    }

    #[test]
    fn gguf_rejects_garbage_and_truncation() {
        assert!(parse_gguf_header(b"NOPE....").is_err());
        let data = synthetic_gguf();
        assert!(parse_gguf_header(&data[..20]).is_err());
        // Absurd counts refused.
        let mut evil = b"GGUF".to_vec();
        evil.extend_from_slice(&3u32.to_le_bytes());
        evil.extend_from_slice(&u64::MAX.to_le_bytes());
        evil.extend_from_slice(&0u64.to_le_bytes());
        assert!(parse_gguf_header(&evil).is_err());
    }

    #[test]
    fn chunk_compress_round_trip() {
        let dir = std::env::temp_dir().join(format!("qumi-model-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("weights.bin");
        let mut data = vec![7u8; 100_000];
        data.extend((0..50_000u32).map(|i| (i % 251) as u8));
        std::fs::write(&src, &data).unwrap();
        let packed = dir.join("weights.bin.quChunk");
        let report = compress_file(&src, &packed, 16_384).unwrap();
        assert!(report.stored_bytes < report.original_bytes, "{report:?}");
        assert!(report.chunks >= 9);
        let back = dir.join("weights.out");
        decompress_file(&packed, &back).unwrap();
        assert_eq!(std::fs::read(&back).unwrap(), data);
        // Corrupt file rejected.
        std::fs::write(dir.join("bad.quChunk"), b"junkjunkjunk").unwrap();
        assert!(decompress_file(&dir.join("bad.quChunk"), &dir.join("x")).is_err());
    }

    #[test]
    fn hf_repo_validation_and_urls() {
        assert_eq!(validate_hf_repo("openai/gpt-oss-20b").unwrap(), "openai/gpt-oss-20b");
        assert!(validate_hf_repo("nope").is_err());
        assert!(validate_hf_repo("../etc/passwd").is_err());
        assert!(validate_hf_repo("a/b/c").is_err());
        assert_eq!(
            hf_resolve_url("openai/gpt-oss-20b", "model.gguf"),
            "https://huggingface.co/openai/gpt-oss-20b/resolve/main/model.gguf"
        );
    }

    #[test]
    fn local_model_registry_add_and_list() {
        let dir = std::env::temp_dir().join(format!("qumi-model-reg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        crate::agent::ensure_agent_layout(&store).unwrap();
        let gguf = dir.join("tiny.gguf");
        std::fs::write(&gguf, synthetic_gguf()).unwrap();
        let entry = add_local_model(&store, &gguf, true).unwrap();
        assert!(entry.compressed);
        let listed = list_models(&store);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "tiny");
    }
}

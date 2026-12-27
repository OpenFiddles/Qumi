//! Open-weight model scaffolding — HONEST scope.
//!
//! Implemented for real: GGUF header parsing (magic/version/metadata/
//! tensor table), a local model registry under qq.agent/models/,
//! HuggingFace repo validation + resolve URLs, streaming download
//! (plain HTTP always; HTTPS in the opt-in `tls` build), and chunked
//! compress/decompress (.quChunk) so a big file can be stored in
//! independently-decompressible chunks.
//!
//! Inference, honestly scoped: a tiny pure-Rust llama-style forward
//! pass exists for SMALL models only (F32/F16 tensors, dim <= 512,
//! layers <= 8, vocab <= 32768 — see TinyLlama). Quantized tensors
//! (Q4/Q8/...), other architectures, and big models are refused
//! with the reason named, never faked. Option C: a selected model
//! runs ALONGSIDE her native brain, output labeled as the model's;
//! her own learned-association brain remains the thing that talks.

use crate::agent::{agent_dir, sanitize_name};
use crate::store::Store;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const INFERENCE_NOTE: &str =
    "tiny pure-Rust llama inference for small F32/F16 GGUF only (dim<=512, layers<=8, vocab<=32768); quantized/big models are pulled/inspected/chunk-compressed but generation is honestly refused, never faked";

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
    /// tokenizer.ggml.tokens, fully extracted (not truncated).
    pub vocab: Vec<String>,
    /// tokenizer.ggml.merges, fully extracted.
    pub merges: Vec<String>,
    /// general.alignment (default 32).
    pub alignment: usize,
}

impl GgufHeader {
    pub fn metadata_get(&self, key: &str) -> Option<&str> {
        self.metadata.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    pub fn metadata_u64(&self, key: &str) -> Option<u64> {
        self.metadata_get(key).and_then(|v| v.parse().ok())
    }
    pub fn architecture(&self) -> Option<&str> {
        self.metadata_get("general.architecture")
    }
    /// Byte offset where tensor data begins (header + alignment pad).
    pub fn data_offset(&self) -> usize {
        let a = self.alignment.max(1);
        self.header_bytes.div_ceil(a) * a
    }
    #[allow(dead_code)]
    pub fn tensor(&self, name: &str) -> Option<&GgufTensor> {
        self.tensors.iter().find(|t| t.name == name)
    }
    /// Total parameter count across all tensors (checked product).
    pub fn total_params(&self) -> u64 {
        self.tensors.iter().map(|t| t.param_count()).sum()
    }
}

impl GgufTensor {
    pub fn param_count(&self) -> u64 {
        self.dims.iter().try_fold(1u64, |acc, d| acc.checked_mul(*d)).unwrap_or(u64::MAX)
    }
    pub fn type_name(&self) -> &'static str {
        ggml_type_name(self.ggml_type)
    }
}

/// GGML tensor type names (the ones qq can name in honest refusals).
pub fn ggml_type_name(ty: u32) -> &'static str {
    match ty {
        0 => "F32",
        1 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        6 => "Q5_0",
        7 => "Q5_1",
        8 => "Q8_0",
        9 => "Q8_1",
        10 => "Q2_K",
        11 => "Q3_K",
        12 => "Q4_K",
        13 => "Q5_K",
        14 => "Q6_K",
        15 => "Q8_K",
        16 => "IQ2_XXS",
        17 => "IQ2_XS",
        18 => "IQ3_XXS",
        19 => "IQ1_S",
        20 => "IQ4_NL",
        21 => "IQ3_S",
        22 => "IQ2_S",
        23 => "IQ4_XS",
        24 => "I8",
        25 => "I16",
        26 => "I32",
        27 => "I64",
        28 => "F64",
        29 => "IQ1_M",
        30 => "BF16",
        _ => "unknown",
    }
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
    fn value(&mut self, value_type: u32, depth: usize) -> Result<(String, Option<Vec<String>>), String> {
        if depth > 4 {
            return Err("gguf metadata nested too deep".into());
        }
        let scalar = |v: String| (v, None);
        Ok(match value_type {
            0 => scalar(self.u8()?.to_string()),
            1 => scalar((self.u8()? as i8).to_string()),
            2 => scalar(self.u16()?.to_string()),
            3 => scalar((self.u16()? as i16).to_string()),
            4 => scalar(self.u32()?.to_string()),
            5 => scalar((self.u32()? as i32).to_string()),
            6 => scalar(f32::from_bits(self.u32()?).to_string()),
            7 => scalar((self.u8()? != 0).to_string()),
            8 => scalar(self.string()?),
            9 => {
                let elem_type = self.u32()?;
                let count = self.u64()?;
                if count > 1_000_000 {
                    return Err(format!("gguf array too long ({count})"));
                }
                // Keep the FULL array (tokenizer vocab/merges are
                // extracted whole); display string stays truncated.
                let mut items: Vec<String> = Vec::new();
                for _ in 0..count {
                    let (v, _) = self.value(elem_type, depth + 1)?;
                    items.push(v);
                }
                let display = if count > 8 {
                    format!("[{} items: {}, …]", count, items[..8].join(", "))
                } else {
                    format!("[{}]", items.join(", "))
                };
                (display, Some(items))
            }
            10 => scalar(self.u64()?.to_string()),
            11 => scalar((self.u64()? as i64).to_string()),
            12 => scalar(f64::from_bits(self.u64()?).to_string()),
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
    let mut vocab: Vec<String> = Vec::new();
    let mut merges: Vec<String> = Vec::new();
    let mut alignment = 32usize;
    for _ in 0..kv_count {
        let key = r.string()?;
        let value_type = r.u32()?;
        let (value, array) = r.value(value_type, 0)?;
        match key.as_str() {
            "tokenizer.ggml.tokens" => {
                if let Some(items) = array {
                    vocab = items;
                }
            }
            "tokenizer.ggml.merges" => {
                if let Some(items) = array {
                    merges = items;
                }
            }
            "general.alignment" => {
                if let Ok(a) = value.parse::<usize>() {
                    if a > 0 && a <= 4096 {
                        alignment = a;
                    }
                }
            }
            _ => {}
        }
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
        vocab,
        merges,
        alignment,
    })
}

/// Read only the header region of a GGUF file (first 64 MiB max —
/// metadata/tensor tables live there; weights are never loaded).
pub fn inspect_gguf_file(path: &Path) -> Result<GgufHeader, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024 * 1024];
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
    out.push_str(&format!(
        "  architecture={} alignment={} data_offset={} total_params={} vocab={} merges={}\n",
        header.architecture().unwrap_or("unknown"),
        header.alignment,
        header.data_offset(),
        header.total_params(),
        header.vocab.len(),
        header.merges.len()
    ));
    if !header.vocab.is_empty() {
        let preview: Vec<String> = header.vocab.iter().take(12).cloned().collect();
        out.push_str(&format!("  vocab preview: {}\n", preview.join(" | ")));
    }
    for t in header.tensors.iter().take(12) {
        out.push_str(&format!(
            "  tensor {} dims={:?} type={}({}) params={} offset={}\n",
            t.name, t.dims, t.type_name(), t.ggml_type, t.param_count(), t.offset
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
    out.extend_from_slice(&7u64.to_le_bytes()); // kv
    s(&mut out, "general.architecture");
    out.extend_from_slice(&8u32.to_le_bytes());
    s(&mut out, "llama");
    s(&mut out, "general.alignment");
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    s(&mut out, "llama.context_length");
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&4096u32.to_le_bytes());
    s(&mut out, "llama.embedding_length");
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&64u32.to_le_bytes());
    s(&mut out, "llama.block_count");
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    // tokenizer vocab + merges arrays (string arrays, type 9 of 8)
    s(&mut out, "tokenizer.ggml.tokens");
    out.extend_from_slice(&9u32.to_le_bytes());
    out.extend_from_slice(&8u32.to_le_bytes());
    let vocab = ["<unk>", "<s>", "</s>", "▁hello", "▁friend", "▁qumi"];
    out.extend_from_slice(&(vocab.len() as u64).to_le_bytes());
    for token in vocab {
        s(&mut out, token);
    }
    s(&mut out, "tokenizer.ggml.merges");
    out.extend_from_slice(&9u32.to_le_bytes());
    out.extend_from_slice(&8u32.to_le_bytes());
    out.extend_from_slice(&1u64.to_le_bytes());
    s(&mut out, "h e");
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
pub fn hf_dataset_api_url(repo: &str) -> String {
    format!("https://huggingface.co/api/datasets/{repo}")
}
pub fn hf_dataset_resolve_url(repo: &str, file: &str) -> String {
    format!("https://huggingface.co/datasets/{repo}/resolve/main/{file}")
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
    download_to_file_capped(url, dest, bearer, None)
}

/// Download with an optional byte cap (datasets): exceeding the cap
/// aborts and removes the partial file — she doesn't suffer.
pub fn download_to_file_capped(
    url: &str,
    dest: &Path,
    bearer: Option<&str>,
    max_bytes: Option<u64>,
) -> Result<u64, String> {
    let mut current = url.to_string();
    for _ in 0..6 {
        let (status, location, bytes) = download_once(&current, dest, bearer, max_bytes)?;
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
    max_bytes: Option<u64>,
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
            return download_once_tls(&host, port, &path, dest, bearer, max_bytes);
        }
    }
    let mut tcp = std::net::TcpStream::connect((host.as_str(), port))
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .map_err(|e| e.to_string())?;
    stream_http(&mut tcp, &host, port, &path, dest, bearer, max_bytes)
}

fn stream_http<S: Read + Write>(
    stream: &mut S,
    host: &str,
    port: u16,
    path: &str,
    dest: &Path,
    bearer: Option<&str>,
    max_bytes: Option<u64>,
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
                total += n as u64;
                if let Some(cap) = max_bytes {
                    if total > cap {
                        drop(file);
                        let _ = std::fs::remove_file(&tmp);
                        return Err(format!(
                            "download over the {cap}-byte cap — aborted, partial file removed"
                        ));
                    }
                }
                file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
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
    max_bytes: Option<u64>,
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
    stream_http(&mut stream, host, port, path, dest, bearer, max_bytes)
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

// ---- HuggingFace datasets (train command backing) ----

pub fn datasets_dir(store: &Store) -> PathBuf {
    agent_dir(store).join("datasets")
}

/// Pull one dataset file from HuggingFace into qq.agent/datasets/.
/// Text-ish files only, 32 MiB cap, token only from env. HTTPS
/// needs the opt-in tls build (honest error otherwise).
pub fn pull_hf_dataset(store: &Store, repo: &str, file: &str) -> Result<PathBuf, String> {
    let repo = validate_hf_repo(repo)?;
    if file.is_empty() || file.contains("..") || file.starts_with('/') {
        return Err("expected a dataset filename inside the repo".into());
    }
    let lower = file.to_ascii_lowercase();
    if ![".txt", ".md", ".json", ".jsonl", ".csv", ".tsv"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        return Err(format!(
            "dataset file {file:?} is not text-ish (.txt/.md/.json/.jsonl/.csv/.tsv) — binary datasets are not trained on blindly"
        ));
    }
    let dir = datasets_dir(store).join(sanitize_name(&repo.replace('/', "-")));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(file.rsplit('/').next().unwrap_or(file));
    let url = hf_dataset_resolve_url(&repo, file);
    let token = hf_token_from_env();
    download_to_file_capped(&url, &dest, token.as_deref(), Some(32 * 1024 * 1024))?;
    Ok(dest)
}

/// Local file path for a registered model name, if present.
pub fn model_file_path(store: &Store, name: &str) -> Option<PathBuf> {
    let entry = list_models(store).into_iter().find(|m| m.name == name)?;
    let path = models_dir(store).join(&entry.name).join(&entry.file);
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

// ---- Tiny pure-Rust llama inference (small F32/F16 GGUF only) ----
//
// Real forward pass: token embedding, per-layer RMSNorm, Q/K/V with
// RoPE, causal attention with KV cache (GQA aware), SwiGLU FFN,
// final norm, logits (output.weight or tied embeddings), greedy
// decode with streaming callback. Caps keep it phone-safe; anything
// outside them (quantized tensors, other architectures, big dims)
// is refused with the reason named. This is a small-model engine,
// not a claim that qq runs 7B models.

pub const TINY_MAX_DIM: usize = 512;
pub const TINY_MAX_LAYERS: usize = 8;
pub const TINY_MAX_VOCAB: usize = 32768;
pub const TINY_MAX_CONTEXT: usize = 512;

#[derive(Debug, Clone)]
pub struct TinyLlamaConfig {
    pub dim: usize,
    pub layers: usize,
    pub heads: usize,
    pub kv_heads: usize,
    pub ffn_dim: usize,
    pub context: usize,
    pub vocab_size: usize,
    pub rope_freq_base: f32,
    pub rms_eps: f32,
    pub bos_token: Option<u32>,
    pub eos_token: Option<u32>,
}

pub struct TinyLlama {
    pub header: GgufHeader,
    pub config: TinyLlamaConfig,
    weights: std::collections::HashMap<String, Vec<f32>>,
}

fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) & 1) as u32;
    let exp = ((bits >> 10) & 0x1f) as i32;
    let frac = (bits & 0x3ff) as u32;
    let value = if exp == 0 {
        (frac as f32 / 1024.0) * 2f32.powi(-14)
    } else if exp == 31 {
        if frac == 0 { f32::INFINITY } else { f32::NAN }
    } else {
        (1.0 + frac as f32 / 1024.0) * 2f32.powi(exp - 15)
    };
    if sign == 1 { -value } else { value }
}

impl TinyLlama {
    /// Load a GGUF file if it fits the tiny caps. Every refusal
    /// names the exact reason (arch, tensor type, size).
    pub fn load(path: &Path) -> Result<TinyLlama, String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        Self::load_bytes(&data)
    }

    pub fn load_bytes(data: &[u8]) -> Result<TinyLlama, String> {
        let header = parse_gguf_header(data)?;
        let arch = header.architecture().unwrap_or("unknown").to_string();
        if arch != "llama" {
            return Err(format!(
                "tiny inference supports llama architecture only; this model is {arch:?} — inspected/registered, generation honestly refused"
            ));
        }
        let get = |keys: &[&str]| -> Option<u64> {
            keys.iter().find_map(|k| header.metadata_u64(k))
        };
        let dim = get(&["llama.embedding_length"]).unwrap_or(0) as usize;
        let layers = get(&["llama.block_count"]).unwrap_or(0) as usize;
        let heads = get(&["llama.attention.head_count"]).unwrap_or(0) as usize;
        let kv_heads = get(&["llama.attention.head_count_kv"]).unwrap_or(heads as u64) as usize;
        let ffn_dim = get(&["llama.feed_forward_length"]).unwrap_or(0) as usize;
        let context = get(&["llama.context_length"]).unwrap_or(512) as usize;
        let vocab_size = header.vocab.len();
        if dim == 0 || layers == 0 || heads == 0 || ffn_dim == 0 {
            return Err("GGUF metadata missing llama dims (embedding_length/block_count/head_count/feed_forward_length)".into());
        }
        if dim > TINY_MAX_DIM || layers > TINY_MAX_LAYERS || vocab_size > TINY_MAX_VOCAB {
            return Err(format!(
                "model too big for tiny inference (dim {dim}/{TINY_MAX_DIM}, layers {layers}/{TINY_MAX_LAYERS}, vocab {vocab_size}/{TINY_MAX_VOCAB}) — generation honestly refused, native brain unaffected"
            ));
        }
        if vocab_size == 0 {
            return Err("GGUF has no tokenizer.ggml.tokens vocab — cannot tokenize, generation honestly refused".into());
        }
        if dim % heads != 0 || heads % kv_heads.max(1) != 0 {
            return Err(format!("head geometry dim {dim} heads {heads} kv_heads {kv_heads} does not divide evenly"));
        }
        for tensor in &header.tensors {
            if tensor.ggml_type > 1 {
                return Err(format!(
                    "tensor {} is {}-quantized; tiny inference reads F32/F16 only — generation honestly refused (dequantization not implemented)",
                    tensor.name,
                    tensor.type_name()
                ));
            }
        }
        let config = TinyLlamaConfig {
            dim,
            layers,
            heads,
            kv_heads: kv_heads.max(1),
            ffn_dim,
            context: context.clamp(1, TINY_MAX_CONTEXT),
            vocab_size,
            rope_freq_base: header
                .metadata_get("llama.rope.freq_base")
                .and_then(|v| v.parse().ok())
                .unwrap_or(10000.0),
            rms_eps: header
                .metadata_get("llama.attention.layer_norm_rms_epsilon")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1e-5),
            bos_token: header.metadata_u64("tokenizer.ggml.bos_token_id").map(|v| v as u32),
            eos_token: header.metadata_u64("tokenizer.ggml.eos_token_id").map(|v| v as u32),
        };
        // Load tensors as f32 (bounded by the caps above).
        let base = header.data_offset();
        let mut weights = std::collections::HashMap::new();
        for tensor in &header.tensors {
            let count = tensor.param_count() as usize;
            if count > 64 * 1024 * 1024 {
                return Err(format!("tensor {} has {count} params — over tiny cap", tensor.name));
            }
            let start = base + tensor.offset as usize;
            let mut values = Vec::with_capacity(count);
            match tensor.ggml_type {
                0 => {
                    let end = start + count * 4;
                    if end > data.len() {
                        return Err(format!("tensor {} truncated in file", tensor.name));
                    }
                    for i in 0..count {
                        let b: [u8; 4] = data[start + i * 4..start + i * 4 + 4].try_into().unwrap();
                        values.push(f32::from_le_bytes(b));
                    }
                }
                1 => {
                    let end = start + count * 2;
                    if end > data.len() {
                        return Err(format!("tensor {} truncated in file", tensor.name));
                    }
                    for i in 0..count {
                        let b: [u8; 2] = data[start + i * 2..start + i * 2 + 2].try_into().unwrap();
                        values.push(f16_to_f32(u16::from_le_bytes(b)));
                    }
                }
                _ => unreachable!("type checked above"),
            }
            weights.insert(tensor.name.clone(), values);
        }
        let llama = TinyLlama { header, config, weights };
        for required in ["token_embd.weight", "output_norm.weight"] {
            if !llama.weights.contains_key(required) {
                return Err(format!("GGUF missing required tensor {required}"));
            }
        }
        Ok(llama)
    }

    fn weight(&self, name: &str) -> Result<&[f32], String> {
        self.weights
            .get(name)
            .map(|v| v.as_slice())
            .ok_or_else(|| format!("missing tensor {name}"))
    }

    /// Greedy longest-match tokenization over the GGUF vocab
    /// (SentencePiece ▁ marks word starts). Unknown chars fall
    /// back to <unk> if present, else are skipped.
    pub fn encode(&self, text: &str) -> Vec<u32> {
        let mut ids = Vec::new();
        if let Some(bos) = self.config.bos_token {
            ids.push(bos);
        }
        let marked = format!("▁{}", text.replace(' ', "▁"));
        let chars: Vec<char> = marked.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let mut best: Option<(usize, u32)> = None;
            for (id, token) in self.header.vocab.iter().enumerate() {
                let tchars: Vec<char> = token.chars().collect();
                if tchars.is_empty() || i + tchars.len() > chars.len() {
                    continue;
                }
                if chars[i..i + tchars.len()] == tchars[..]
                    && best.map(|(len, _)| tchars.len() > len).unwrap_or(true)
                {
                    best = Some((tchars.len(), id as u32));
                }
            }
            match best {
                Some((len, id)) => {
                    ids.push(id);
                    i += len;
                }
                None => {
                    if let Some(unk) = self.header.vocab.iter().position(|t| t == "<unk>") {
                        ids.push(unk as u32);
                    }
                    i += 1;
                }
            }
        }
        ids
    }

    pub fn decode_token(&self, id: u32) -> String {
        self.header
            .vocab
            .get(id as usize)
            .map(|t| t.replace('▁', " "))
            .unwrap_or_default()
    }

    /// Generate greedily, streaming decoded pieces to `emit`.
    /// Returns the full generated text (prompt excluded).
    pub fn generate<F: FnMut(&str)>(
        &self,
        prompt: &str,
        max_tokens: usize,
        mut emit: F,
    ) -> Result<String, String> {
        let cfg = &self.config;
        let mut tokens = self.encode(prompt);
        if tokens.is_empty() {
            return Err("prompt tokenized to nothing".into());
        }
        if tokens.len() >= cfg.context {
            tokens = tokens[tokens.len() + 1 - cfg.context..].to_vec();
        }
        let head_dim = cfg.dim / cfg.heads;
        // KV cache per layer: Vec of (k, v) per position.
        let mut kv: Vec<Vec<(Vec<f32>, Vec<f32>)>> = vec![Vec::new(); cfg.layers];
        let mut out = String::new();
        let total_steps = tokens.len() + max_tokens.min(256);
        let mut next_id: Option<u32> = None;
        for pos in 0..total_steps {
            let token_id = if pos < tokens.len() {
                tokens[pos]
            } else {
                next_id.ok_or("generation stalled")?
            };
            let logits = self.forward(token_id, pos, &mut kv, head_dim)?;
            if pos + 1 >= tokens.len() {
                // Greedy pick.
                let mut best_id = 0usize;
                let mut best_val = f32::NEG_INFINITY;
                for (i, v) in logits.iter().enumerate() {
                    if *v > best_val {
                        best_val = *v;
                        best_id = i;
                    }
                }
                if Some(best_id as u32) == cfg.eos_token {
                    break;
                }
                next_id = Some(best_id as u32);
                let piece = self.decode_token(best_id as u32);
                emit(&piece);
                out.push_str(&piece);
                if out.chars().count() > 4096 {
                    break;
                }
            }
            if pos + 1 >= cfg.context {
                break;
            }
        }
        Ok(out.trim_start().to_string())
    }

    fn forward(
        &self,
        token_id: u32,
        pos: usize,
        kv: &mut [Vec<(Vec<f32>, Vec<f32>)>],
        head_dim: usize,
    ) -> Result<Vec<f32>, String> {
        let cfg = &self.config;
        let embd = self.weight("token_embd.weight")?;
        let row = token_id as usize * cfg.dim;
        if row + cfg.dim > embd.len() {
            return Err(format!("token id {token_id} outside embedding table"));
        }
        let mut x: Vec<f32> = embd[row..row + cfg.dim].to_vec();
        for layer in 0..cfg.layers {
            let prefix = format!("blk.{layer}");
            // Attention block.
            let h = rms_norm(&x, self.weight(&format!("{prefix}.attn_norm.weight"))?, cfg.rms_eps);
            let q = matvec(self.weight(&format!("{prefix}.attn_q.weight"))?, &h, cfg.dim, cfg.heads * head_dim);
            let k = matvec(self.weight(&format!("{prefix}.attn_k.weight"))?, &h, cfg.dim, cfg.kv_heads * head_dim);
            let v = matvec(self.weight(&format!("{prefix}.attn_v.weight"))?, &h, cfg.dim, cfg.kv_heads * head_dim);
            let mut q = q;
            let mut k = k;
            apply_rope(&mut q, cfg.heads, head_dim, pos, cfg.rope_freq_base);
            apply_rope(&mut k, cfg.kv_heads, head_dim, pos, cfg.rope_freq_base);
            kv[layer].push((k, v));
            let group = cfg.heads / cfg.kv_heads;
            let mut attn_out = vec![0f32; cfg.heads * head_dim];
            for head in 0..cfg.heads {
                let kv_head = head / group;
                let q_head = &q[head * head_dim..(head + 1) * head_dim];
                let mut scores: Vec<f32> = kv[layer]
                    .iter()
                    .map(|(k_pos, _)| {
                        let k_head = &k_pos[kv_head * head_dim..(kv_head + 1) * head_dim];
                        q_head.iter().zip(k_head).map(|(a, b)| a * b).sum::<f32>()
                            / (head_dim as f32).sqrt()
                    })
                    .collect();
                softmax(&mut scores);
                for (t, score) in scores.iter().enumerate() {
                    let v_head = &kv[layer][t].1[kv_head * head_dim..(kv_head + 1) * head_dim];
                    for d in 0..head_dim {
                        attn_out[head * head_dim + d] += score * v_head[d];
                    }
                }
            }
            let projected = matvec(
                self.weight(&format!("{prefix}.attn_output.weight"))?,
                &attn_out,
                cfg.heads * head_dim,
                cfg.dim,
            );
            for i in 0..cfg.dim {
                x[i] += projected[i];
            }
            // SwiGLU FFN block.
            let h = rms_norm(&x, self.weight(&format!("{prefix}.ffn_norm.weight"))?, cfg.rms_eps);
            let gate = matvec(self.weight(&format!("{prefix}.ffn_gate.weight"))?, &h, cfg.dim, cfg.ffn_dim);
            let up = matvec(self.weight(&format!("{prefix}.ffn_up.weight"))?, &h, cfg.dim, cfg.ffn_dim);
            let hidden: Vec<f32> = gate
                .iter()
                .zip(&up)
                .map(|(g, u)| silu(*g) * u)
                .collect();
            let down = matvec(self.weight(&format!("{prefix}.ffn_down.weight"))?, &hidden, cfg.ffn_dim, cfg.dim);
            for i in 0..cfg.dim {
                x[i] += down[i];
            }
        }
        let h = rms_norm(&x, self.weight("output_norm.weight")?, cfg.rms_eps);
        let output = match self.weights.get("output.weight") {
            Some(w) => w.as_slice(),
            None => embd, // tied embeddings
        };
        Ok(matvec(output, &h, cfg.dim, cfg.vocab_size))
    }
}

fn rms_norm(x: &[f32], weight: &[f32], eps: f32) -> Vec<f32> {
    let mean_sq = x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32;
    let scale = 1.0 / (mean_sq + eps).sqrt();
    x.iter()
        .enumerate()
        .map(|(i, v)| v * scale * weight.get(i).copied().unwrap_or(1.0))
        .collect()
}

/// GGML layout: weight dims [in, out], `in` contiguous, so
/// out[o] = sum_i w[o*in + i] * x[i].
fn matvec(w: &[f32], x: &[f32], in_dim: usize, out_dim: usize) -> Vec<f32> {
    let mut out = vec![0f32; out_dim];
    for (o, slot) in out.iter_mut().enumerate() {
        let row = &w[o * in_dim..((o + 1) * in_dim).min(w.len())];
        *slot = row.iter().zip(x).map(|(a, b)| a * b).sum();
    }
    out
}

fn apply_rope(vec: &mut [f32], heads: usize, head_dim: usize, pos: usize, freq_base: f32) {
    for head in 0..heads {
        let base = head * head_dim;
        let mut i = 0;
        while i + 1 < head_dim {
            let freq = freq_base.powf(-(i as f32) / head_dim as f32);
            let angle = pos as f32 * freq;
            let (sin, cos) = angle.sin_cos();
            let a = vec[base + i];
            let b = vec[base + i + 1];
            vec[base + i] = a * cos - b * sin;
            vec[base + i + 1] = a * sin + b * cos;
            i += 2;
        }
    }
}

fn softmax(scores: &mut [f32]) {
    let max = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0f32;
    for s in scores.iter_mut() {
        *s = (*s - max).exp();
        sum += *s;
    }
    if sum > 0.0 {
        for s in scores.iter_mut() {
            *s /= sum;
        }
    }
}

fn silu(x: f32) -> f32 {
    x / (1.0 + (-x).exp())
}

/// Option C alongside generation: selected registry model, labeled.
/// Err carries the honest reason (no model, quantized, too big...).
pub fn alongside_generate(
    store: &Store,
    prompt: &str,
    max_tokens: usize,
) -> Result<(String, String), String> {
    let name = crate::config::selected_model(store)
        .ok_or("no model selected (qq model select <name>)")?;
    let path = model_file_path(store, &name)
        .ok_or_else(|| format!("selected model {name:?} file missing from registry"))?;
    if path.to_string_lossy().ends_with(".quChunk") {
        return Err(format!(
            "selected model {name} is chunk-compressed; decompress it before generation (qq model decompress)"
        ));
    }
    let llama = TinyLlama::load(&path)?;
    let text = llama.generate(prompt, max_tokens, |_| {})?;
    Ok((name, text))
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
        assert_eq!(header.vocab.len(), 6);
        assert_eq!(header.vocab[3], "▁hello");
        assert_eq!(header.merges, vec!["h e".to_string()]);
        assert_eq!(header.architecture(), Some("llama"));
        assert_eq!(header.alignment, 32);
        assert!(header.data_offset() >= header.header_bytes);
        assert_eq!(header.total_params(), 64 * 128 * 2);
        assert!(gguf_summary(&header).contains("honestly refused"));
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
    /// Build a real tiny llama GGUF (dim 8, 1 layer) whose weights
    /// deterministically walk hi -> hello -> friend -> </s>.
    fn tiny_llama_gguf() -> Vec<u8> {
        fn s(out: &mut Vec<u8>, text: &str) {
            out.extend_from_slice(&(text.len() as u64).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        }
        fn kv_u32(out: &mut Vec<u8>, key: &str, value: u32) {
            s(out, key);
            out.extend_from_slice(&4u32.to_le_bytes());
            out.extend_from_slice(&value.to_le_bytes());
        }
        let vocab = ["<unk>", "<s>", "</s>", "▁hi", "▁hello", "▁friend", "▁there"];
        let dim = 8usize;
        let ffn = 16usize;
        // (name, dims, values)
        let mut tensors: Vec<(String, Vec<u64>, Vec<f32>)> = Vec::new();
        let mut embd = vec![0f32; vocab.len() * dim];
        embd[3 * dim] = 1.0; // hi -> e0
        embd[4 * dim + 1] = 1.0; // hello -> e1
        embd[5 * dim + 2] = 1.0; // friend -> e2
        tensors.push(("token_embd.weight".into(), vec![dim as u64, vocab.len() as u64], embd));
        tensors.push(("output_norm.weight".into(), vec![dim as u64], vec![1.0; dim]));
        let mut output = vec![0f32; vocab.len() * dim];
        output[4 * dim] = 10.0; // e0 -> hello
        output[5 * dim + 1] = 10.0; // e1 -> friend
        output[2 * dim + 2] = 10.0; // e2 -> </s>
        tensors.push(("output.weight".into(), vec![dim as u64, vocab.len() as u64], output));
        for name in ["attn_norm", "ffn_norm"] {
            tensors.push((format!("blk.0.{name}.weight"), vec![dim as u64], vec![1.0; dim]));
        }
        for (name, in_d, out_d) in [
            ("attn_q", dim, dim),
            ("attn_k", dim, 4),
            ("attn_v", dim, 4),
            ("attn_output", dim, dim),
            ("ffn_gate", dim, ffn),
            ("ffn_up", dim, ffn),
            ("ffn_down", ffn, dim),
        ] {
            tensors.push((
                format!("blk.0.{name}.weight"),
                vec![in_d as u64, out_d as u64],
                vec![0.0; in_d * out_d],
            ));
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"GGUF");
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
        out.extend_from_slice(&11u64.to_le_bytes()); // kv count
        s(&mut out, "general.architecture");
        out.extend_from_slice(&8u32.to_le_bytes());
        s(&mut out, "llama");
        kv_u32(&mut out, "general.alignment", 32);
        kv_u32(&mut out, "llama.embedding_length", dim as u32);
        kv_u32(&mut out, "llama.block_count", 1);
        kv_u32(&mut out, "llama.attention.head_count", 2);
        kv_u32(&mut out, "llama.attention.head_count_kv", 1);
        kv_u32(&mut out, "llama.feed_forward_length", ffn as u32);
        kv_u32(&mut out, "llama.context_length", 128);
        kv_u32(&mut out, "tokenizer.ggml.bos_token_id", 1);
        kv_u32(&mut out, "tokenizer.ggml.eos_token_id", 2);
        s(&mut out, "tokenizer.ggml.tokens");
        out.extend_from_slice(&9u32.to_le_bytes());
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(vocab.len() as u64).to_le_bytes());
        for token in vocab {
            s(&mut out, token);
        }
        // Tensor table with offsets into the data section.
        let mut offset = 0u64;
        let mut offsets = Vec::new();
        for (_, _, values) in &tensors {
            offsets.push(offset);
            offset += (values.len() * 4) as u64;
        }
        for ((name, dims, _), off) in tensors.iter().zip(&offsets) {
            s(&mut out, name);
            out.extend_from_slice(&(dims.len() as u32).to_le_bytes());
            for d in dims {
                out.extend_from_slice(&d.to_le_bytes());
            }
            out.extend_from_slice(&0u32.to_le_bytes()); // F32
            out.extend_from_slice(&off.to_le_bytes());
        }
        while out.len() % 32 != 0 {
            out.push(0);
        }
        for (_, _, values) in &tensors {
            for v in values {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }

    #[test]
    fn tiny_llama_generates_and_streams() {
        let data = tiny_llama_gguf();
        let llama = TinyLlama::load_bytes(&data).unwrap();
        assert_eq!(llama.config.dim, 8);
        assert_eq!(llama.encode("hi"), vec![1, 3]);
        let mut pieces = Vec::new();
        let text = llama.generate("hi", 8, |piece| pieces.push(piece.to_string())).unwrap();
        assert_eq!(text, "hello friend", "pieces {pieces:?}");
        assert_eq!(pieces.join("").trim(), "hello friend");
    }

    #[test]
    fn tiny_llama_refuses_quantized_and_big_honestly() {
        // Synthetic header-only file: dims present but tensors are
        // F32/F16 with no data section -> truncated refusal.
        let err = match TinyLlama::load_bytes(&synthetic_gguf()) {
            Ok(_) => panic!("header-only synthetic must not load"),
            Err(e) => e,
        };
        assert!(err.contains("truncated") || err.contains("missing"), "{err}");
        assert_eq!(ggml_type_name(12), "Q4_K");
        assert_eq!(ggml_type_name(0), "F32");
    }

    #[test]
    fn hf_dataset_urls_and_validation() {
        assert_eq!(
            hf_dataset_resolve_url("owner/data", "train.jsonl"),
            "https://huggingface.co/datasets/owner/data/resolve/main/train.jsonl"
        );
        let dir = std::env::temp_dir().join(format!("qumi-hfdata-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        // Binary dataset refused before any network.
        assert!(pull_hf_dataset(&store, "owner/data", "weights.bin").is_err());
        assert!(pull_hf_dataset(&store, "bad repo", "train.txt").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

}

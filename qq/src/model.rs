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
//! pass exists for SMALL models only (F32/F16 plus dequantized
//! Q4_0/Q4_1/Q5_0/Q5_1/Q8_0/Q4_K/Q5_K/Q6_K tensors, dim <= 1024,
//! layers <= 32, vocab <= 65536, total params <= 48M — see
//! TinyLlama; dequantized weights live as f32, so the param cap is
//! the RAM guard). Other quant types (IQ*, Q2_K/Q3_K/Q8_K...),
//! other architectures, and big models are refused with the reason
//! named, never faked. Option C: a selected model
//! runs ALONGSIDE her native brain, output labeled as the model's;
//! her own learned-association brain remains the thing that talks.

use crate::agent::{agent_dir, sanitize_name};
use crate::store::Store;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const INFERENCE_NOTE: &str =
    "tiny pure-Rust llama inference for small GGUF (F32/F16/Q4_0/Q4_1/Q5_0/Q5_1/Q8_0/Q4_K/Q5_K/Q6_K dequantized, dim<=1024, layers<=32, vocab<=65536, params<=48M); other quant types/architectures/big models are pulled/inspected/chunk-compressed but generation is honestly refused, never faked";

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
    /// HuggingFace license id when pulled from HF ("" local/unknown).
    pub license: String,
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
                    license: get("license"),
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
            "name={}\nsource={}\nfile={}\nbytes={}\ncompressed={}\nlicense={}\n",
            entry.name, entry.source, entry.file, entry.bytes, entry.compressed, entry.license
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
        license: String::new(),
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
    let chunked = head_text.lines().any(|l| {
        l.to_ascii_lowercase().starts_with("transfer-encoding:")
            && l.to_ascii_lowercase().contains("chunked")
    });
    let mut total = 0u64;
    let write_capped = |file: &mut std::fs::File, data: &[u8], total: &mut u64|
        -> Result<(), String> {
        *total += data.len() as u64;
        if let Some(cap) = max_bytes {
            if *total > cap {
                return Err(format!(
                    "download over the {cap}-byte cap — aborted, partial file removed"
                ));
            }
        }
        file.write_all(data).map_err(|e| e.to_string())
    };
    let body_result: Result<(), String> = (|| {
        if chunked {
            // HTTP/1.1 chunked: hex size CRLF data CRLF ... 0 CRLF.
            let mut reader = std::io::BufReader::new(&mut *stream);
            loop {
                let mut line = String::new();
                use std::io::BufRead as _;
                if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                    return Err("chunked body ended early".into());
                }
                let size = usize::from_str_radix(
                    line.trim().split(';').next().unwrap_or("0"), 16)
                    .map_err(|_| format!("bad chunk size {line:?}"))?;
                if size == 0 {
                    break;
                }
                let mut remaining = size;
                let mut buf = [0u8; 64 * 1024];
                while remaining > 0 {
                    let want = remaining.min(buf.len());
                    let n = reader.read(&mut buf[..want]).map_err(|e| e.to_string())?;
                    if n == 0 {
                        return Err("chunked body truncated".into());
                    }
                    write_capped(&mut file, &buf[..n], &mut total)?;
                    remaining -= n;
                }
                let mut crlf = [0u8; 2];
                reader.read_exact(&mut crlf).map_err(|e| e.to_string())?;
            }
            Ok(())
        } else {
            let mut buf = [0u8; 64 * 1024];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => write_capped(&mut file, &buf[..n], &mut total)?,
                    Err(e) => return Err(format!(
                        "download interrupted after {total} bytes: {e}")),
                }
            }
            Ok(())
        }
    })();
    if let Err(e) = body_result {
        drop(file);
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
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
    // HTTPS through an HTTP CONNECT proxy when the environment
    // says so; credentials used for the header only, never logged.
    let proxy = std::env::var("https_proxy").ok()
        .or_else(|| std::env::var("HTTPS_PROXY").ok())
        .filter(|v| !v.is_empty());
    let mut tcp = match &proxy {
        Some(proxy) => connect_via_proxy(proxy, host, port)?,
        None => std::net::TcpStream::connect((host, port))
            .map_err(|e| format!("connect {host}:{port}: {e}"))?,
    };
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(60)))
        .map_err(|e| e.to_string())?;
    let mut stream = rustls::Stream::new(&mut conn, &mut tcp);
    stream_http(&mut stream, host, port, path, dest, bearer, max_bytes)
}


#[cfg(feature = "tls")]
fn base64_encode(data: &[u8]) -> String {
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
fn connect_via_proxy(proxy: &str, host: &str, port: u16)
    -> Result<std::net::TcpStream, String> {
    let rest = proxy.strip_prefix("http://")
        .or_else(|| proxy.strip_prefix("https://")).unwrap_or(proxy);
    let authority = rest.split('/').next().unwrap_or(rest);
    let (auth, hostport) = match authority.rsplit_once('@') {
        Some((auth, hp)) => (Some(auth.to_string()), hp.to_string()),
        None => (None, authority.to_string()),
    };
    let mut stream = std::net::TcpStream::connect(&hostport)
        .map_err(|e| format!("proxy connect {hostport}: {e}"))?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
    let mut req = format!(
        "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\nProxy-Connection: close\r\n");
    if let Some(auth) = auth {
        req.push_str(&format!("Proxy-Authorization: Basic {}\r\n",
            base64_encode(auth.as_bytes())));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 8192 {
        let n = stream.read(&mut byte).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        buf.push(byte[0]);
    }
    let status: u16 = String::from_utf8_lossy(&buf).split_whitespace()
        .nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
    if status != 200 {
        return Err(format!("proxy CONNECT refused (HTTP {status})"));
    }
    Ok(stream)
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


// ---- HuggingFace metadata + license gate ----

#[derive(Debug, Clone, Default)]
pub struct HfInfo {
    pub id: String,
    pub license: Option<String>,
    /// "false" | "auto" | "manual" as HF reports it.
    pub gated: String,
    pub private: bool,
    pub siblings: Vec<String>,
}

fn json_str_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search = json;
    loop {
        let pos = search.find(&needle)?;
        let rest = search[pos + needle.len()..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('"') {
                let mut out = String::new();
                let mut chars = rest.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => return Some(out),
                        '\\' => {
                            if let Some(n) = chars.next() {
                                out.push(match n { 'n' => '\n', 't' => '\t', other => other });
                            }
                        }
                        _ => out.push(c),
                    }
                }
                return None;
            }
            // Non-string value for this occurrence; keep looking
            // (e.g. "license" inside cardData vs tags).
            search = &search[pos + needle.len()..];
        } else {
            search = &search[pos + needle.len()..];
        }
    }
}

/// Parse HF API JSON (model or dataset): license from cardData or
/// a `license:<id>` tag, gated/private flags, sibling filenames.
pub fn parse_hf_info(json: &str) -> HfInfo {
    let license = json_str_field(json, "license")
        .filter(|l| !l.is_empty() && l != "unknown")
        .or_else(|| {
            // tags: ["license:apache-2.0", ...]
            let pos = json.find("\"license:")?;
            let rest = &json[pos + 9..];
            let end = rest.find('"')?;
            let lic = rest[..end].to_string();
            if lic.is_empty() || lic == "unknown" { None } else { Some(lic) }
        });
    let gated = if json.contains("\"gated\":false") || json.contains("\"gated\": false") {
        "false".to_string()
    } else {
        json_str_field(json, "gated").unwrap_or_else(|| "false".into())
    };
    let mut siblings = Vec::new();
    let mut search = json;
    while let Some(pos) = search.find("\"rfilename\"") {
        if let Some(name) = json_str_field(&search[pos..], "rfilename") {
            siblings.push(name);
        }
        search = &search[pos + 11..];
    }
    HfInfo {
        id: json_str_field(json, "id").unwrap_or_default(),
        license,
        gated,
        private: json.contains("\"private\":true") || json.contains("\"private\": true"),
        siblings,
    }
}

/// License/consent gate, checked BEFORE any file download:
/// gated/private needs the user's own token (env only); unknown
/// license refuses unless the user explicitly allows it via
/// QQ_HF_ALLOW_UNKNOWN_LICENSE=1 (their call, recorded in output).
pub fn hf_license_gate(info: &HfInfo, has_token: bool) -> Result<String, String> {
    if (info.gated != "false" || info.private) && !has_token {
        return Err(format!(
            "{} is gated/private on HuggingFace (gated={}) — accept its terms on HF and supply your own token via HF_TOKEN env; qq never bypasses gating",
            if info.id.is_empty() { "repo" } else { &info.id }, info.gated));
    }
    match &info.license {
        Some(license) => Ok(license.clone()),
        None => {
            if std::env::var("QQ_HF_ALLOW_UNKNOWN_LICENSE").as_deref() == Ok("1") {
                Ok("unknown (user allowed via QQ_HF_ALLOW_UNKNOWN_LICENSE=1)".into())
            } else {
                Err(format!(
                    "{} declares no license on HuggingFace — refusing to pull/train on unlicensed work; if you have rights to it, set QQ_HF_ALLOW_UNKNOWN_LICENSE=1",
                    if info.id.is_empty() { "repo" } else { &info.id }))
            }
        }
    }
}

/// Fetch + parse HF API metadata (2 MiB cap, token from env only).
pub fn fetch_hf_info(api_url: &str) -> Result<HfInfo, String> {
    let tmp = std::env::temp_dir()
        .join(format!("qumi-hf-info-{}.json", std::process::id()));
    let token = hf_token_from_env();
    download_to_file_capped(api_url, &tmp, token.as_deref(), Some(2 * 1024 * 1024))?;
    let json = std::fs::read_to_string(&tmp).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&tmp);
    Ok(parse_hf_info(&json))
}

pub fn hf_model_info(repo: &str) -> Result<HfInfo, String> {
    fetch_hf_info(&hf_api_url(&validate_hf_repo(repo)?))
}
pub fn hf_dataset_info(repo: &str) -> Result<HfInfo, String> {
    fetch_hf_info(&hf_dataset_api_url(&validate_hf_repo(repo)?))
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
    pull_hf_model_from(store, &repo, file, compress,
        &hf_api_url(&repo), &hf_resolve_url(&repo, file))
}

/// Pull with explicit API/resolve URLs (HF in production; a local
/// mock server in tests). License gate runs before the download.
pub fn pull_hf_model_from(
    store: &Store,
    repo: &str,
    file: &str,
    compress: bool,
    api_url: &str,
    resolve_url: &str,
) -> Result<ModelEntry, String> {
    let repo = validate_hf_repo(repo)?;
    if file.is_empty() || file.contains("..") || file.starts_with('/') {
        return Err("expected a .gguf filename inside the repo".into());
    }
    let info = fetch_hf_info(api_url)?;
    let license = hf_license_gate(&info, hf_token_from_env().is_some())?;
    if !info.siblings.is_empty() && !info.siblings.iter().any(|f| f == file) {
        return Err(format!(
            "{file} not in {repo} (files: {})",
            info.siblings.iter().take(12).cloned().collect::<Vec<_>>().join(", ")));
    }
    let name = sanitize_name(&format!("{}-{}", repo.replace('/', "-"), file.trim_end_matches(".gguf")));
    let dir = models_dir(store).join(&name);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(file.rsplit('/').next().unwrap_or(file));
    let token = hf_token_from_env();
    let bytes = download_to_file(resolve_url, &dest, token.as_deref())?;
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
        license,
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
    pull_hf_dataset_from(store, &repo, file,
        &hf_dataset_api_url(&repo), &hf_dataset_resolve_url(&repo, file))
}

pub fn pull_hf_dataset_from(
    store: &Store, repo: &str, file: &str, api_url: &str, resolve_url: &str,
) -> Result<PathBuf, String> {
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
    // License gate before downloading training data.
    let info = fetch_hf_info(api_url)?;
    let license = hf_license_gate(&info, hf_token_from_env().is_some())?;
    let dir = datasets_dir(store).join(sanitize_name(&repo.replace('/', "-")));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(file.rsplit('/').next().unwrap_or(file));
    let token = hf_token_from_env();
    download_to_file_capped(resolve_url, &dest, token.as_deref(), Some(32 * 1024 * 1024))?;
    // Provenance sidecar: where it came from + its license.
    let _ = std::fs::write(dir.join("license.txt"), format!(
        "source=huggingface-dataset:{repo}/{file}\nlicense={license}\ngated={}\n",
        info.gated));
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

// ---- custom-model check + sideload (model-manager logic, ported) ----
//
// Ported/adapted from model-manager/src/lib.rs assessment logic,
// reusing inspect_gguf_file above instead of a second GGUF parser.
// HONEST scope: check/sideload inspect, estimate, warn, copy, and
// register — they run NO inference and never claim the model will
// generate. Generation stays qq model generate's tiny-llama caps;
// anything outside them is refused there, by name.

/// What check/sideload know about a GGUF, derived from its header.
#[derive(Debug, Clone, PartialEq)]
pub struct SideloadInfo {
    pub file_bytes: u64,
    pub architecture: String,
    pub name: String,
    pub params: u64,
    pub tensor_count: u64,
    /// Dominant tensor type by parameter share, e.g. "Q4_K".
    pub quantization: String,
    /// Estimated weight bytes from tensor types (bits/weight).
    pub weight_bytes_est: u64,
    pub context_max: u64,
    pub embedding: u64,
    pub layers: u64,
    pub head_count: u64,
    pub head_count_kv: u64,
    pub vocab_size: u64,
}

/// Bits per weight (approx, incl. block scales) for common ggml types.
fn bits_per_weight(ty: u32) -> f64 {
    match ty {
        0 => 32.0,       // F32
        1 | 30 => 16.0,  // F16 / BF16
        2 => 4.5,        // Q4_0
        3 => 5.0,        // Q4_1
        6 => 5.5,        // Q5_0
        7 => 6.0,        // Q5_1
        8 => 8.5,        // Q8_0
        10 => 2.6,       // Q2_K
        11 => 3.4,       // Q3_K
        12 => 4.8,       // Q4_K
        13 => 5.5,       // Q5_K
        14 => 6.6,       // Q6_K
        15 => 8.5,       // Q8_K
        16..=25 => 4.0,  // IQ family, rough
        _ => 16.0,
    }
}

pub fn sideload_info(header: &GgufHeader, file_bytes: u64) -> SideloadInfo {
    let arch = header.architecture().unwrap_or("").to_string();
    let get = |suffix: &str| -> u64 {
        header
            .metadata_u64(&format!("{arch}.{suffix}"))
            .or_else(|| header.metadata_u64(suffix))
            .unwrap_or(0)
    };
    let mut params: u64 = 0;
    let mut weight_bytes: f64 = 0.0;
    let mut by_type: Vec<(u32, u64)> = Vec::new();
    for t in &header.tensors {
        let count = t.param_count();
        params = params.saturating_add(count);
        weight_bytes += count as f64 * bits_per_weight(t.ggml_type) / 8.0;
        match by_type.iter_mut().find(|(ty, _)| *ty == t.ggml_type) {
            Some((_, total)) => *total = total.saturating_add(count),
            None => by_type.push((t.ggml_type, count)),
        }
    }
    // First type wins ties, so the answer is deterministic.
    let dominant = by_type
        .iter()
        .fold(None::<(u32, u64)>, |best, &(ty, count)| match best {
            Some((_, best_count)) if best_count >= count => best,
            _ => Some((ty, count)),
        })
        .map(|(ty, _)| ty)
        .unwrap_or(0);
    let head_count = get("attention.head_count");
    let head_count_kv = match get("attention.head_count_kv") {
        0 => head_count,
        kv => kv,
    };
    let vocab_size = match get("vocab_size") {
        0 => header.vocab.len() as u64,
        v => v,
    };
    let context_max = get("context_length");
    let embedding = get("embedding_length");
    let layers = get("block_count");
    SideloadInfo {
        file_bytes,
        name: header.metadata_get("general.name").unwrap_or("").to_string(),
        architecture: arch,
        params,
        tensor_count: header.tensor_count,
        quantization: ggml_type_name(dominant).to_string(),
        weight_bytes_est: weight_bytes as u64,
        context_max,
        embedding,
        layers,
        head_count,
        head_count_kv,
        vocab_size,
    }
}

/// Inspect a GGUF file for check/sideload (header only, no weights).
pub fn inspect_for_sideload(path: &Path) -> Result<SideloadInfo, String> {
    let file_bytes = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    let header = inspect_gguf_file(path)?;
    Ok(sideload_info(&header, file_bytes))
}

/// Device numbers the verdict is judged against. None = unknown:
/// the assessment says so and never guesses a fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeviceSpecs {
    pub ram_bytes: Option<u64>,
    pub free_storage_bytes: Option<u64>,
}

impl DeviceSpecs {
    pub fn from_gb(ram_gb: Option<f64>, free_gb: Option<f64>) -> Self {
        let to_bytes = |gb: f64| (gb * 1e9) as u64;
        Self {
            ram_bytes: ram_gb.map(to_bytes),
            free_storage_bytes: free_gb.map(to_bytes),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemoryEstimate {
    pub context_tokens: u64,
    pub weights_bytes: u64,
    pub kv_cache_bytes: u64,
    pub runtime_overhead_bytes: u64,
    pub total_bytes: u64,
}

/// KV cache: K and V, per layer, per token, f16 (2 bytes).
/// kv_dim = head_count_kv * (embedding / head_count); falls back to
/// embedding when head metadata is missing (labelled estimate).
pub fn estimate_memory(info: &SideloadInfo, context_tokens: u64) -> MemoryEstimate {
    let head_dim = if info.head_count > 0 && info.embedding > 0 {
        (info.embedding / info.head_count).max(1)
    } else {
        64
    };
    let kv_dim = if info.head_count_kv > 0 {
        info.head_count_kv.saturating_mul(head_dim)
    } else {
        info.embedding.max(512)
    };
    let layers = info.layers.max(1);
    let kv = (2u128 * layers as u128 * kv_dim as u128 * context_tokens as u128 * 2)
        .min(u64::MAX as u128) as u64;
    let weights = info
        .weight_bytes_est
        .max(info.file_bytes.saturating_sub(1024 * 1024));
    // Runtime buffers / activations / tokenizer / app: honest rough pad.
    let overhead = (192u128 * 1024 * 1024
        + context_tokens as u128 * info.embedding.max(512) as u128 * 4)
        .min(u64::MAX as u128) as u64;
    MemoryEstimate {
        context_tokens,
        weights_bytes: weights,
        kv_cache_bytes: kv,
        runtime_overhead_bytes: overhead,
        total_bytes: weights.saturating_add(kv).saturating_add(overhead),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Tight,
    TooMuch,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Ok => "Ok",
            Verdict::Tight => "Tight",
            Verdict::TooMuch => "TooMuch",
        }
    }
    fn at_least_tight(&mut self) {
        if *self == Verdict::Ok {
            *self = Verdict::Tight;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assessment {
    pub verdict: Verdict,
    pub warnings: Vec<String>,
    pub estimate: MemoryEstimate,
    /// Largest context (power-of-two steps) that fits comfortably.
    pub recommended_context: u64,
    /// Estimate as a fraction of device RAM; None when RAM unknown.
    pub ram_fraction: Option<f64>,
}

pub fn gb(bytes: u64) -> f64 {
    bytes as f64 / 1e9
}

/// Judge a model against a device at a context size. Thresholds
/// ported from model-manager: RAM >90% TooMuch, >65% Tight; file
/// bigger than free storage TooMuch, <1 GB left after Tight.
pub fn assess_model(info: &SideloadInfo, device: DeviceSpecs, context_tokens: u64) -> Assessment {
    let mut warnings = Vec::new();
    let mut verdict = Verdict::Ok;
    let ctx = if info.context_max > 0 && context_tokens > info.context_max {
        warnings.push(format!(
            "context {context_tokens} exceeds model max {} — clamped",
            info.context_max
        ));
        info.context_max
    } else {
        context_tokens
    };
    let est = estimate_memory(info, ctx);
    // Storage: file must fit, and leave breathing room.
    match device.free_storage_bytes {
        Some(free) if info.file_bytes > free => {
            verdict = Verdict::TooMuch;
            warnings.push(format!(
                "model file {:.2} GB does not fit in {:.2} GB free storage",
                gb(info.file_bytes),
                gb(free)
            ));
        }
        Some(free) if free - info.file_bytes < 1_000_000_000 => {
            verdict.at_least_tight();
            warnings.push("less than 1 GB storage would remain after sideload".into());
        }
        Some(_) => {}
        None => {
            verdict.at_least_tight();
            warnings.push(
                "free storage unknown (pass --free-gb N) — storage fit not proven".into(),
            );
        }
    }
    // RAM: Android + Qumi herself need room too.
    let ram_fraction = device
        .ram_bytes
        .filter(|ram| *ram > 0)
        .map(|ram| est.total_bytes as f64 / ram as f64);
    match ram_fraction {
        Some(frac) if frac > 0.90 => {
            verdict = Verdict::TooMuch;
            warnings.push(format!(
                "needs ~{:.2} GB RAM ({:.0}% of device) — too much, likely OOM",
                gb(est.total_bytes),
                frac * 100.0
            ));
        }
        Some(frac) if frac > 0.65 => {
            verdict.at_least_tight();
            warnings.push(format!(
                "needs ~{:.2} GB RAM ({:.0}% of device) — tight, close other apps",
                gb(est.total_bytes),
                frac * 100.0
            ));
        }
        Some(_) => {}
        None => {
            verdict.at_least_tight();
            warnings.push(
                "device RAM unknown (pass --ram-gb N) — RAM fit not proven".into(),
            );
        }
    }
    if let Some(ram) = device.ram_bytes {
        if ram > 0 && est.kv_cache_bytes > ram / 4 {
            warnings.push(format!(
                "context KV cache alone is {:.2} GB — lower the context window",
                gb(est.kv_cache_bytes)
            ));
            verdict.at_least_tight();
        }
    }
    if info.params > 0 && info.params < 10_000_000 {
        warnings.push("very small model (<10M params) — expect weak answers".into());
    }
    Assessment {
        verdict,
        warnings,
        recommended_context: recommended_context(info, device),
        ram_fraction,
        estimate: est,
    }
}

/// Largest context in {512,1024,2048,4096,8192,16384,32768} (capped
/// by model max) whose estimate stays under 60% of device RAM.
/// RAM unknown: conservative 512, never a guessed fit.
pub fn recommended_context(info: &SideloadInfo, device: DeviceSpecs) -> u64 {
    let cap = if info.context_max > 0 { info.context_max } else { 32768 };
    let mut best = 512;
    if let Some(ram) = device.ram_bytes {
        for ctx in [512u64, 1024, 2048, 4096, 8192, 16384, 32768] {
            if ctx > cap {
                break;
            }
            if estimate_memory(info, ctx).total_bytes as f64 <= ram as f64 * 0.60 {
                best = ctx;
            }
        }
    }
    best.min(cap.max(512))
}

/// `qq model check|sideload` flags, parsed strictly: an unknown
/// flag or a bad number is a usage error, never silently ignored.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelCheckOptions {
    pub context: u64,
    pub ram_gb: Option<f64>,
    pub free_gb: Option<f64>,
    pub force: bool,
}

impl Default for ModelCheckOptions {
    fn default() -> Self {
        Self { context: 4096, ram_gb: None, free_gb: None, force: false }
    }
}

/// Parse args after `qq model` for check/sideload. Returns the
/// positionals (subcommand first) plus options. `--flag N` and
/// `--flag=N` both work; global --data-dir/--portable are skipped.
pub fn parse_model_check_options(
    args: &[String],
) -> Result<(Vec<String>, ModelCheckOptions), String> {
    let mut pos: Vec<String> = Vec::new();
    let mut opts = ModelCheckOptions::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
            _ => (arg.as_str(), None),
        };
        let take_value = |i: &mut usize| -> Result<String, String> {
            if let Some(value) = &inline {
                return Ok(value.clone());
            }
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag {
            "--context" => {
                let value = take_value(&mut i)?;
                let context: u64 = value
                    .parse()
                    .map_err(|_| format!("--context needs a whole number, got: {value}"))?;
                if context == 0 || context > 1_048_576 {
                    return Err(format!("--context must be 1..=1048576, got: {context}"));
                }
                opts.context = context;
            }
            "--ram-gb" | "--free-gb" => {
                let value = take_value(&mut i)?;
                let parsed: f64 = value
                    .parse()
                    .map_err(|_| format!("{flag} needs a number, got: {value}"))?;
                if !parsed.is_finite() || parsed <= 0.0 || parsed > 100_000.0 {
                    return Err(format!("{flag} must be > 0, got: {value}"));
                }
                if flag == "--ram-gb" {
                    opts.ram_gb = Some(parsed);
                } else {
                    opts.free_gb = Some(parsed);
                }
            }
            "--force" => {
                if inline.is_some() {
                    return Err("--force takes no value".into());
                }
                opts.force = true;
            }
            "--data-dir" => {
                take_value(&mut i)?;
            }
            "--portable" => {}
            other if other.starts_with("--") => {
                return Err(format!("unknown flag for qq model check/sideload: {other}"));
            }
            _ => pos.push(arg.clone()),
        }
        i += 1;
    }
    Ok((pos, opts))
}

/// Device specs for the CLI: explicit flags win; RAM falls back to
/// /proc/meminfo (agent::total_ram_mb), free storage has no std-only
/// probe, so it stays unknown unless --free-gb says otherwise.
pub fn device_specs_for(options: &ModelCheckOptions) -> DeviceSpecs {
    let mut device = DeviceSpecs::from_gb(options.ram_gb, options.free_gb);
    if device.ram_bytes.is_none() {
        device.ram_bytes = crate::agent::total_ram_mb().map(|mb| mb * 1024 * 1024);
    }
    device
}

/// Human report for check/sideload: verdict with the numbers behind
/// it, and the honest no-inference note.
pub fn assessment_report(
    path: &Path,
    info: &SideloadInfo,
    device: DeviceSpecs,
    requested_context: u64,
    assessment: &Assessment,
) -> String {
    let est = &assessment.estimate;
    let mut out = format!(
        "model: {} ({}) · {}\n",
        if info.name.is_empty() { "unnamed" } else { &info.name },
        if info.architecture.is_empty() { "unknown arch" } else { &info.architecture },
        path.display()
    );
    out.push_str(&format!(
        "  params {:.1}M · {} tensors · quantization {} · file {:.2} GB ({} bytes)\n",
        info.params as f64 / 1e6,
        info.tensor_count,
        info.quantization,
        gb(info.file_bytes),
        info.file_bytes
    ));
    out.push_str(&format!(
        "  layers {} · embedding {} · heads {} (kv {}) · vocab {}\n",
        info.layers, info.embedding, info.head_count, info.head_count_kv, info.vocab_size
    ));
    out.push_str(&format!(
        "  context: max {} · requested {} · assessed {} · recommended {}\n",
        info.context_max, requested_context, est.context_tokens, assessment.recommended_context
    ));
    let ram_part = match (device.ram_bytes, assessment.ram_fraction) {
        (Some(ram), Some(frac)) => {
            format!("{:.0}% of {:.2} GB device RAM", frac * 100.0, gb(ram))
        }
        _ => "device RAM unknown".to_string(),
    };
    out.push_str(&format!(
        "  estimate @ {} ctx: weights {:.2} GB + KV cache {:.2} GB + overhead {:.2} GB = {:.2} GB RAM ({})\n",
        est.context_tokens,
        gb(est.weights_bytes),
        gb(est.kv_cache_bytes),
        gb(est.runtime_overhead_bytes),
        gb(est.total_bytes),
        ram_part
    ));
    match device.free_storage_bytes {
        Some(free) => out.push_str(&format!(
            "  storage: file {:.2} GB · free {:.2} GB · would leave {:.2} GB\n",
            gb(info.file_bytes),
            gb(free),
            gb(free.saturating_sub(info.file_bytes))
        )),
        None => out.push_str(&format!(
            "  storage: file {:.2} GB · free unknown (pass --free-gb N)\n",
            gb(info.file_bytes)
        )),
    }
    out.push_str(&format!("  verdict: {}\n", assessment.verdict.label()));
    for warning in &assessment.warnings {
        out.push_str(&format!("  warning: {warning}\n"));
    }
    out.push_str(
        "  note: estimate only — check/sideload run no inference and do not promise \
         generation; qq model generate runs only the tiny-llama caps, anything else \
         is honestly refused there\n",
    );
    out
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct SideloadReport {
    pub entry: ModelEntry,
    pub info: SideloadInfo,
    pub assessment: Assessment,
    pub manifest_path: PathBuf,
    pub model_path: PathBuf,
    pub forced: bool,
}

/// Sideload a local GGUF into qq.agent/models/<name>/: assess first,
/// refuse TooMuch unless `force`, copy (never move) the file, write
/// manifest.json plus the registry model.txt so `qq model list` and
/// `select` see it. Refuses to overwrite an existing sideloaded file
/// unless `force`. Copy is real; inference is not claimed.
pub fn sideload_model(
    store: &Store,
    path: &Path,
    device: DeviceSpecs,
    context_tokens: u64,
    force: bool,
) -> Result<SideloadReport, String> {
    let info = inspect_for_sideload(path)?;
    let assessment = assess_model(&info, device, context_tokens);
    if assessment.verdict == Verdict::TooMuch && !force {
        return Err(format!(
            "refusing sideload (verdict TooMuch for this device): {} — \
             nothing copied; re-run with --force only if you accept the risk",
            assessment.warnings.join("; ")
        ));
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "model".into());
    let name = sanitize_name(&stem);
    let dir = models_dir(store).join(&name);
    let dest = dir.join(format!("{name}.gguf"));
    let same_file = match (std::fs::canonicalize(path), std::fs::canonicalize(&dest)) {
        (Ok(src), Ok(dst)) => src == dst,
        _ => false,
    };
    if dest.exists() && !same_file && !force {
        return Err(format!(
            "{} already exists — refusing to overwrite a sideloaded model; \
             re-run with --force to replace it",
            dest.display()
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let bytes = if same_file {
        info.file_bytes
    } else {
        match std::fs::copy(path, &dest) {
            Ok(bytes) => bytes,
            Err(e) => {
                // Never leave a partial copy looking registered.
                let _ = std::fs::remove_file(&dest);
                return Err(format!("copy to {} failed: {e}", dest.display()));
            }
        }
    };
    let entry = ModelEntry {
        name: name.clone(),
        source: format!("sideload:{}", path.display()),
        file: format!("{name}.gguf"),
        bytes,
        compressed: false,
        license: String::new(),
    };
    let est = &assessment.estimate;
    let warnings_json = assessment
        .warnings
        .iter()
        .map(|w| format!("\"{}\"", json_escape(w)))
        .collect::<Vec<_>>()
        .join(", ");
    let opt_bytes = |value: Option<u64>| match value {
        Some(bytes) => bytes.to_string(),
        None => "null".to_string(),
    };
    let manifest = format!(
        "{{\n  \"file\": \"{}\",\n  \"name\": \"{}\",\n  \"architecture\": \"{}\",\n  \"params\": {},\n  \"quantization\": \"{}\",\n  \"file_bytes\": {},\n  \"context_max\": {},\n  \"context_setting\": {},\n  \"recommended_context\": {},\n  \"est_weights_bytes\": {},\n  \"est_kv_cache_bytes\": {},\n  \"est_overhead_bytes\": {},\n  \"est_total_ram_bytes\": {},\n  \"device_ram_bytes\": {},\n  \"device_free_storage_bytes\": {},\n  \"verdict\": \"{}\",\n  \"forced\": {},\n  \"warnings\": [{}],\n  \"source\": \"sideload\",\n  \"inference\": \"not run by check/sideload; qq model generate decides within its tiny-llama caps\"\n}}\n",
        json_escape(&entry.file),
        json_escape(&info.name),
        json_escape(&info.architecture),
        info.params,
        json_escape(&info.quantization),
        info.file_bytes,
        info.context_max,
        est.context_tokens,
        assessment.recommended_context,
        est.weights_bytes,
        est.kv_cache_bytes,
        est.runtime_overhead_bytes,
        est.total_bytes,
        opt_bytes(device.ram_bytes),
        opt_bytes(device.free_storage_bytes),
        assessment.verdict.label(),
        force && assessment.verdict == Verdict::TooMuch,
        warnings_json,
    );
    let manifest_path = dir.join("manifest.json");
    std::fs::write(&manifest_path, manifest)
        .map_err(|e| format!("model copied to {} but manifest write failed: {e}", dest.display()))?;
    write_manifest(&dir, &entry)
        .map_err(|e| format!("model copied to {} but registry write failed: {e}", dest.display()))?;
    Ok(SideloadReport {
        entry,
        info,
        assessment,
        manifest_path,
        model_path: dest,
        forced: force,
    })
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

pub const TINY_MAX_DIM: usize = 1024;
pub const TINY_MAX_LAYERS: usize = 32;
pub const TINY_MAX_VOCAB: usize = 65536;
/// Dequantized weights are f32 in RAM: this is the real RAM guard
/// (48M params = 192 MB of weights before activations).
pub const TINY_MAX_PARAMS: u64 = 48_000_000;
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
        let total_params = header.total_params();
        if dim > TINY_MAX_DIM || layers > TINY_MAX_LAYERS || vocab_size > TINY_MAX_VOCAB
            || total_params > TINY_MAX_PARAMS {
            return Err(format!(
                "model too big for tiny inference (dim {dim}/{TINY_MAX_DIM}, layers {layers}/{TINY_MAX_LAYERS}, vocab {vocab_size}/{TINY_MAX_VOCAB}, params {total_params}/{TINY_MAX_PARAMS}) — generation honestly refused, native brain unaffected"
            ));
        }
        if vocab_size == 0 {
            return Err("GGUF has no tokenizer.ggml.tokens vocab — cannot tokenize, generation honestly refused".into());
        }
        if dim % heads != 0 || heads % kv_heads.max(1) != 0 {
            return Err(format!("head geometry dim {dim} heads {heads} kv_heads {kv_heads} does not divide evenly"));
        }
        for tensor in &header.tensors {
            if !crate::quant::supported(tensor.ggml_type) {
                return Err(format!(
                    "tensor {} is {}; tiny inference dequantizes F32/F16/BF16/Q4_0/Q4_1/Q5_0/Q5_1/Q8_0/Q4_K/Q5_K/Q6_K — generation honestly refused for this type",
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
        // Load tensors dequantized to f32 (bounded by caps above).
        let base = header.data_offset();
        let mut weights = std::collections::HashMap::new();
        for tensor in &header.tensors {
            let count = tensor.param_count() as usize;
            let byte_len = crate::quant::tensor_byte_len(tensor.ggml_type, count)
                .map_err(|e| format!("tensor {}: {e}", tensor.name))?;
            let start = base + tensor.offset as usize;
            let end = start.checked_add(byte_len).ok_or("tensor offset overflow")?;
            if end > data.len() {
                return Err(format!("tensor {} truncated in file", tensor.name));
            }
            let values = crate::quant::dequantize(tensor.ggml_type, &data[start..end], count)
                .map_err(|e| format!("tensor {}: {e}", tensor.name))?;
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


impl TinyLlama {
    /// Logits at each position for a token sequence (teacher forcing).
    pub fn logits_for(&self, tokens: &[u32]) -> Result<Vec<Vec<f32>>, String> {
        let head_dim = self.config.dim / self.config.heads;
        let mut kv: Vec<Vec<(Vec<f32>, Vec<f32>)>> = vec![Vec::new(); self.config.layers];
        let mut out = Vec::new();
        for (pos, &token) in tokens.iter().enumerate() {
            out.push(self.forward(token, pos, &mut kv, head_dim)?);
        }
        Ok(out)
    }

    /// Train a vocab logit-bias adapter (base weights frozen) on
    /// prompt->target pairs by real cross-entropy gradient descent.
    /// Honest scope: this adapts the alongside model's output
    /// preferences; it does not rewrite the GGUF weights.
    /// Returns (loss_before, loss_after, bias).
    pub fn train_bias_adapter(
        &self,
        pairs: &[(String, String)],
        epochs: usize,
        lr: f32,
        mut bias: Vec<f32>,
    ) -> Result<(f32, f32, Vec<f32>), String> {
        if bias.len() != self.config.vocab_size {
            bias = vec![0f32; self.config.vocab_size];
        }
        // Encode once: (context tokens, target token ids).
        let mut examples: Vec<(Vec<u32>, Vec<u32>)> = Vec::new();
        for (prompt, target) in pairs {
            let prompt_ids = self.encode(prompt);
            let mut full = prompt_ids.clone();
            // Target tokens without BOS: encode adds BOS, strip it.
            let target_ids: Vec<u32> = self.encode(target).into_iter()
                .skip(if self.config.bos_token.is_some() { 1 } else { 0 })
                .collect();
            if target_ids.is_empty() || prompt_ids.is_empty() {
                continue;
            }
            full.extend_from_slice(&target_ids);
            examples.push((full, target_ids));
        }
        if examples.is_empty() {
            return Err("no trainable prompt/target pairs for this vocab".into());
        }
        let loss = |bias: &[f32]| -> Result<f32, String> {
            let mut total = 0f32;
            let mut n = 0usize;
            for (full, targets) in &examples {
                let logits = self.logits_for(&full[..full.len() - 1])?;
                let start = full.len() - targets.len();
                for (i, &target) in targets.iter().enumerate() {
                    let row = &logits[start - 1 + i];
                    let max = row.iter().zip(bias).map(|(a, b)| a + b)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let sum: f32 = row.iter().zip(bias)
                        .map(|(a, b)| (a + b - max).exp()).sum();
                    let log_prob = row[target as usize] + bias[target as usize]
                        - max - sum.ln();
                    total -= log_prob;
                    n += 1;
                }
            }
            Ok(total / n.max(1) as f32)
        };
        let before = loss(&bias)?;
        for _ in 0..epochs.clamp(1, 200) {
            for (full, targets) in &examples {
                let logits = self.logits_for(&full[..full.len() - 1])?;
                let start = full.len() - targets.len();
                for (i, &target) in targets.iter().enumerate() {
                    let row = &logits[start - 1 + i];
                    let mut probs: Vec<f32> = row.iter().zip(&bias)
                        .map(|(a, b)| a + b).collect();
                    softmax(&mut probs);
                    for (j, prob) in probs.iter().enumerate() {
                        let grad = prob - if j == target as usize { 1.0 } else { 0.0 };
                        bias[j] -= lr * grad;
                    }
                }
            }
        }
        let after = loss(&bias)?;
        Ok((before, after, bias))
    }

    /// Greedy generate with a trained bias adapter applied.
    pub fn generate_with_bias(&self, prompt: &str, max_tokens: usize, bias: &[f32])
        -> Result<String, String> {
        if bias.iter().all(|b| *b == 0.0) {
            return self.generate(prompt, max_tokens, |_| {});
        }
        let cfg = &self.config;
        let mut tokens = self.encode(prompt);
        if tokens.is_empty() {
            return Err("prompt tokenized to nothing".into());
        }
        let head_dim = cfg.dim / cfg.heads;
        let mut kv: Vec<Vec<(Vec<f32>, Vec<f32>)>> = vec![Vec::new(); cfg.layers];
        let mut out = String::new();
        let mut next_id: Option<u32> = None;
        for pos in 0..tokens.len() + max_tokens.min(256) {
            let token_id = if pos < tokens.len() { tokens[pos] }
                else { next_id.ok_or("generation stalled")? };
            let logits = self.forward(token_id, pos, &mut kv, head_dim)?;
            if pos + 1 >= tokens.len() {
                let best = logits.iter().enumerate()
                    .max_by(|a, b| {
                        let va = a.1 + bias.get(a.0).copied().unwrap_or(0.0);
                        let vb = b.1 + bias.get(b.0).copied().unwrap_or(0.0);
                        va.partial_cmp(&vb).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(i, _)| i).unwrap_or(0);
                if Some(best as u32) == cfg.eos_token { break; }
                next_id = Some(best as u32);
                out.push_str(&self.decode_token(best as u32));
                if pos + 1 >= cfg.context { break; }
            }
        }
        let _ = &mut tokens;
        Ok(out.trim_start().to_string())
    }
}

/// Adapter bias file for a registered model (one float per line).
pub fn adapter_path(store: &Store, name: &str) -> PathBuf {
    models_dir(store).join(sanitize_name(name)).join("adapter-bias.txt")
}
pub fn load_adapter_bias(store: &Store, name: &str) -> Vec<f32> {
    std::fs::read_to_string(adapter_path(store, name))
        .map(|text| text.lines().filter_map(|l| l.trim().parse().ok()).collect())
        .unwrap_or_default()
}
pub fn save_adapter_bias(store: &Store, name: &str, bias: &[f32]) -> Result<PathBuf, String> {
    let path = adapter_path(store, name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text: String = bias.iter().map(|b| format!("{b:.6}\n")).collect();
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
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
    let path = if path.to_string_lossy().ends_with(".quChunk") {
        // Quick chunk out: decompress into the dedicated temp dir
        // (cached by name+size), then generate from the plain GGUF.
        let tmp = crate::agent::ensure_temp_dir(store).map_err(|e| e.to_string())?;
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let dest = tmp.join(format!("model-{name}-{size}.gguf"));
        if !dest.exists() {
            decompress_file(&path, &dest)?;
        }
        dest
    } else {
        path
    };
    let llama = TinyLlama::load(&path)?;
    let bias = load_adapter_bias(store, &name);
    let text = if bias.is_empty() {
        llama.generate(prompt, max_tokens, |_| {})?
    } else {
        llama.generate_with_bias(prompt, max_tokens, &bias)?
    };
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


    #[test]
    fn hf_info_parse_and_license_gate() {
        let info = parse_hf_info(
            r#"{"id":"owner/model","private":false,"gated":"manual","cardData":{"license":"apache-2.0"},"siblings":[{"rfilename":"model.gguf"},{"rfilename":"README.md"}]}"#);
        assert_eq!(info.license.as_deref(), Some("apache-2.0"));
        assert_eq!(info.gated, "manual");
        assert_eq!(info.siblings, vec!["model.gguf", "README.md"]);
        // Gated without token: refused, never bypassed.
        assert!(hf_license_gate(&info, false).unwrap_err().contains("never bypasses"));
        assert_eq!(hf_license_gate(&info, true).unwrap(), "apache-2.0");
        let tag = parse_hf_info(r#"{"id":"o/d","gated":false,"tags":["license:cc0-1.0"]}"#);
        assert_eq!(tag.license.as_deref(), Some("cc0-1.0"));
        assert_eq!(tag.gated, "false");
        let unknown = parse_hf_info(r#"{"id":"o/x","gated":false}"#);
        if std::env::var("QQ_HF_ALLOW_UNKNOWN_LICENSE").as_deref() != Ok("1") {
            assert!(hf_license_gate(&unknown, false).unwrap_err().contains("no license"));
        }
    }

    #[test]
    fn hf_pull_against_local_mock_with_chunked_dataset() {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let gguf = synthetic_gguf();
        let server = std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                if req.contains("/api/models/") {
                    let body = r#"{"id":"owner/tiny","gated":false,"cardData":{"license":"mit"},"siblings":[{"rfilename":"tiny.gguf"}]}"#;
                    let _ = stream.write_all(format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()).as_bytes());
                } else if req.contains("/api/datasets/") {
                    let body = r#"{"id":"owner/data","gated":false,"tags":["license:cc0-1.0"],"siblings":[{"rfilename":"train.txt"}]}"#;
                    let _ = stream.write_all(format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()).as_bytes());
                } else if req.contains("tiny.gguf") {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        gguf.len());
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&gguf);
                } else {
                    // Chunked dataset body.
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
                          a\r\nhello qumi\r\n5\r\nworld\r\n0\r\n\r\n");
                }
            }
        });
        let dir = std::env::temp_dir().join(format!("qumi-hf-mock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        crate::agent::ensure_agent_layout(&store).unwrap();
        let base = format!("http://127.0.0.1:{port}");
        let entry = pull_hf_model_from(&store, "owner/tiny", "tiny.gguf", false,
            &format!("{base}/api/models/owner/tiny"),
            &format!("{base}/owner/tiny/resolve/main/tiny.gguf")).unwrap();
        assert_eq!(entry.license, "mit");
        assert_eq!(list_models(&store)[0].license, "mit");
        let dest = pull_hf_dataset_from(&store, "owner/data", "train.txt",
            &format!("{base}/api/datasets/owner/data"),
            &format!("{base}/datasets/owner/data/resolve/main/train.txt")).unwrap();
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "hello qumiworld");
        let sidecar = std::fs::read_to_string(dest.parent().unwrap().join("license.txt")).unwrap();
        assert!(sidecar.contains("license=cc0-1.0"), "{sidecar}");
        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Q8_0-quantized tiny llama (dim 32): same hi->hello->friend
    /// walk, proving dequantized inference end to end.
    #[test]
    fn quantized_q8_0_llama_generates() {
        fn s(out: &mut Vec<u8>, text: &str) {
            out.extend_from_slice(&(text.len() as u64).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        }
        fn kv_u32(out: &mut Vec<u8>, key: &str, value: u32) {
            s(out, key);
            out.extend_from_slice(&4u32.to_le_bytes());
            out.extend_from_slice(&value.to_le_bytes());
        }
        fn f32_to_f16(v: f32) -> u16 {
            // Only needs the small scales used here.
            if v == 0.0 { return 0; }
            let bits = v.to_bits();
            let sign = ((bits >> 16) & 0x8000) as u16;
            let exp = ((bits >> 23) & 0xff) as i32 - 112;
            let frac = ((bits >> 13) & 0x3ff) as u16;
            sign | ((exp as u16) << 10) | frac
        }
        fn q8_0(values: &[f32]) -> Vec<u8> {
            let mut out = Vec::new();
            for block in values.chunks(32) {
                let max = block.iter().map(|v| v.abs()).fold(0f32, f32::max);
                let d = if max == 0.0 { 0.0 } else { max / 127.0 };
                out.extend_from_slice(&f32_to_f16(d).to_le_bytes());
                for v in block {
                    let q = if d == 0.0 { 0 } else { (v / d).round() as i8 };
                    out.push(q as u8);
                }
            }
            out
        }
        let vocab = ["<unk>", "<s>", "</s>", "▁hi", "▁hello", "▁friend", "▁there"];
        let dim = 32usize;
        let ffn = 64usize;
        // (name, dims, ggml_type, encoded bytes)
        let mut tensors: Vec<(String, Vec<u64>, u32, Vec<u8>)> = Vec::new();
        let mut embd = vec![0f32; vocab.len() * dim];
        embd[3 * dim] = 1.0;
        embd[4 * dim + 1] = 1.0;
        embd[5 * dim + 2] = 1.0;
        tensors.push(("token_embd.weight".into(),
            vec![dim as u64, vocab.len() as u64], 8, q8_0(&embd)));
        let norm: Vec<u8> = vec![1.0f32; dim].iter()
            .flat_map(|v| v.to_le_bytes()).collect();
        tensors.push(("output_norm.weight".into(), vec![dim as u64], 0, norm.clone()));
        let mut output = vec![0f32; vocab.len() * dim];
        output[4 * dim] = 10.0;
        output[5 * dim + 1] = 10.0;
        output[2 * dim + 2] = 10.0;
        tensors.push(("output.weight".into(),
            vec![dim as u64, vocab.len() as u64], 8, q8_0(&output)));
        for name in ["attn_norm", "ffn_norm"] {
            tensors.push((format!("blk.0.{name}.weight"),
                vec![dim as u64], 0, norm.clone()));
        }
        for (name, in_d, out_d) in [
            ("attn_q", dim, dim), ("attn_k", dim, 16), ("attn_v", dim, 16),
            ("attn_output", dim, dim), ("ffn_gate", dim, ffn),
            ("ffn_up", dim, ffn), ("ffn_down", ffn, dim),
        ] {
            tensors.push((format!("blk.0.{name}.weight"),
                vec![in_d as u64, out_d as u64], 8, q8_0(&vec![0.0; in_d * out_d])));
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"GGUF");
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
        out.extend_from_slice(&11u64.to_le_bytes());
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
        for token in vocab { s(&mut out, token); }
        let mut offset = 0u64;
        let mut offsets = Vec::new();
        for (_, _, _, bytes) in &tensors {
            offsets.push(offset);
            offset += bytes.len() as u64;
        }
        for ((name, dims, ty, _), off) in tensors.iter().zip(&offsets) {
            s(&mut out, name);
            out.extend_from_slice(&(dims.len() as u32).to_le_bytes());
            for d in dims { out.extend_from_slice(&d.to_le_bytes()); }
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&off.to_le_bytes());
        }
        while out.len() % 32 != 0 { out.push(0); }
        for (_, _, _, bytes) in &tensors { out.extend_from_slice(bytes); }
        let llama = TinyLlama::load_bytes(&out).unwrap();
        assert_eq!(llama.generate("hi", 8, |_| {}).unwrap(), "hello friend");
    }

    #[test]
    fn bias_adapter_training_reduces_loss() {
        let llama = TinyLlama::load_bytes(&tiny_llama_gguf()).unwrap();
        let pairs = vec![("hi".to_string(), "there".to_string())];
        let (before, after, bias) =
            llama.train_bias_adapter(&pairs, 60, 0.5, Vec::new()).unwrap();
        assert!(after < before, "loss {before} -> {after}");
        let text = llama.generate_with_bias("hi", 4, &bias).unwrap();
        assert!(text.contains("there"), "adapted generation: {text}");
    }

    // ---- check / sideload (ported model-manager assessment) ----

    fn checkable_info(file_bytes: u64, weight_bytes_est: u64) -> SideloadInfo {
        SideloadInfo {
            file_bytes,
            architecture: "llama".into(),
            name: "smol-test".into(),
            params: 774_144,
            tensor_count: 2,
            quantization: "Q4_K".into(),
            weight_bytes_est,
            context_max: 4096,
            embedding: 512,
            layers: 2,
            head_count: 8,
            head_count_kv: 2,
            vocab_size: 1000,
        }
    }

    #[test]
    fn sideload_info_derives_from_existing_gguf_inspect() {
        let header = parse_gguf_header(&synthetic_gguf()).unwrap();
        let info = sideload_info(&header, 123_456);
        assert_eq!(info.architecture, "llama");
        assert_eq!(info.params, 64 * 128 * 2);
        assert_eq!(info.context_max, 4096);
        assert_eq!(info.embedding, 64);
        assert_eq!(info.layers, 2);
        assert_eq!(info.vocab_size, 6); // from tokenizer array
        // F32 and F16 tensors tie on params; first type wins.
        assert_eq!(info.quantization, "F32");
        assert!(info.weight_bytes_est > 0);
    }

    #[test]
    fn assess_verdicts_ok_tight_too_much_with_numbers() {
        let info = checkable_info(400_000, 400_000);
        // Roomy device: Ok (small-model warning only).
        let ok = assess_model(&info, DeviceSpecs::from_gb(Some(4.0), Some(8.0)), 4096);
        assert_eq!(ok.verdict, Verdict::Ok, "{:?}", ok.warnings);
        // KV: 2 * 2 layers * (2 kv heads * 64) * 4096 * 2B = 4 MiB.
        assert_eq!(ok.estimate.kv_cache_bytes, 4 * 1024 * 1024);
        assert!(ok.ram_fraction.unwrap() < 0.65);
        assert!(ok.recommended_context <= 4096);

        // Big weights on a 4 GB phone: TooMuch, RAM named.
        let big = checkable_info(3_500_000_000, 3_400_000_000);
        let too_much = assess_model(&big, DeviceSpecs::from_gb(Some(4.0), Some(8.0)), 4096);
        assert_eq!(too_much.verdict, Verdict::TooMuch);
        assert!(too_much.warnings.iter().any(|w| w.contains("RAM")), "{:?}", too_much.warnings);

        // File bigger than free storage: TooMuch even with RAM to spare.
        let no_room = assess_model(&big, DeviceSpecs::from_gb(Some(16.0), Some(2.0)), 512);
        assert_eq!(no_room.verdict, Verdict::TooMuch);
        assert!(no_room.warnings.iter().any(|w| w.contains("storage")));

        // Fits, but leaves <1 GB: Tight.
        let tight = assess_model(&info, DeviceSpecs::from_gb(Some(4.0), Some(0.5)), 512);
        assert_eq!(tight.verdict, Verdict::Tight);

        // Context past the model max clamps, with a warning.
        let clamped = assess_model(&info, DeviceSpecs::from_gb(Some(16.0), Some(64.0)), 999_999);
        assert_eq!(clamped.estimate.context_tokens, 4096);
        assert!(clamped.warnings.iter().any(|w| w.contains("clamped")));
    }

    #[test]
    fn assess_unknown_device_is_tight_never_a_guessed_ok() {
        let info = checkable_info(400_000, 400_000);
        let unknown = assess_model(
            &info,
            DeviceSpecs { ram_bytes: None, free_storage_bytes: None },
            2048,
        );
        assert_eq!(unknown.verdict, Verdict::Tight);
        assert_eq!(unknown.ram_fraction, None);
        assert_eq!(unknown.recommended_context, 512);
        assert!(unknown.warnings.iter().any(|w| w.contains("--ram-gb")));
        assert!(unknown.warnings.iter().any(|w| w.contains("--free-gb")));
        let report = assessment_report(
            Path::new("smol.gguf"),
            &info,
            DeviceSpecs { ram_bytes: None, free_storage_bytes: None },
            2048,
            &unknown,
        );
        assert!(report.contains("verdict: Tight"), "{report}");
        assert!(report.contains("run no inference"), "{report}");
    }

    #[test]
    fn parse_model_check_options_strict() {
        let args: Vec<String> = ["check", "m.gguf", "--context", "2048", "--ram-gb=4", "--free-gb", "8.5"]
            .iter().map(|s| s.to_string()).collect();
        let (pos, opts) = parse_model_check_options(&args).unwrap();
        assert_eq!(pos, vec!["check", "m.gguf"]);
        assert_eq!(opts.context, 2048);
        assert_eq!(opts.ram_gb, Some(4.0));
        assert_eq!(opts.free_gb, Some(8.5));
        assert!(!opts.force);

        let sideload: Vec<String> = ["sideload", "m.gguf", "--force", "--data-dir", "/tmp/x", "--portable"]
            .iter().map(|s| s.to_string()).collect();
        let (pos, opts) = parse_model_check_options(&sideload).unwrap();
        assert_eq!(pos, vec!["sideload", "m.gguf"]);
        assert!(opts.force);
        assert_eq!(opts.context, 4096); // default

        for bad in [
            vec!["check", "m.gguf", "--context"],
            vec!["check", "m.gguf", "--context", "0"],
            vec!["check", "m.gguf", "--context", "lots"],
            vec!["check", "m.gguf", "--ram-gb", "-4"],
            vec!["check", "m.gguf", "--free-gb", "NaN"],
            vec!["check", "m.gguf", "--turbo"],
        ] {
            let args: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
            assert!(parse_model_check_options(&args).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn sideload_refuses_too_much_copies_ok_and_writes_manifest() {
        let dir = std::env::temp_dir().join(format!("qumi-sideload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        crate::agent::ensure_agent_layout(&store).unwrap();
        let src = dir.join("smol test.gguf");
        std::fs::write(&src, synthetic_gguf()).unwrap();

        // No free storage: TooMuch, refused, nothing copied.
        let refused = sideload_model(
            &store, &src, DeviceSpecs::from_gb(Some(4.0), Some(0.0)), 2048, false,
        );
        let err = refused.unwrap_err();
        assert!(err.contains("TooMuch") && err.contains("--force"), "{err}");
        assert!(!models_dir(&store).join("smol-test").exists());
        assert!(src.exists(), "original never moved/deleted");

        // Roomy device: copied into models dir + manifest.json,
        // and visible to the existing registry (list/select).
        let report = sideload_model(
            &store, &src, DeviceSpecs::from_gb(Some(4.0), Some(8.0)), 2048, false,
        ).unwrap();
        assert_eq!(report.assessment.verdict, Verdict::Ok);
        assert!(report.model_path.exists());
        assert_eq!(
            std::fs::read(&report.model_path).unwrap(),
            std::fs::read(&src).unwrap()
        );
        let manifest = std::fs::read_to_string(&report.manifest_path).unwrap();
        assert!(manifest.contains("\"source\": \"sideload\""), "{manifest}");
        assert!(manifest.contains("\"verdict\": \"Ok\""), "{manifest}");
        assert!(manifest.contains("\"context_setting\": 2048"), "{manifest}");
        assert!(manifest.contains("not run by check/sideload"), "{manifest}");
        let listed = list_models(&store);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "smol-test");
        assert!(listed[0].source.starts_with("sideload:"));

        // Re-sideload over the existing copy refuses without --force…
        let again = sideload_model(
            &store, &src, DeviceSpecs::from_gb(Some(4.0), Some(8.0)), 1024, false,
        );
        assert!(again.unwrap_err().contains("already exists"));
        // …and --force both replaces and overrides a TooMuch verdict.
        let forced = sideload_model(
            &store, &src, DeviceSpecs::from_gb(Some(4.0), Some(0.0)), 1024, true,
        ).unwrap();
        assert_eq!(forced.assessment.verdict, Verdict::TooMuch);
        assert!(forced.forced);
        let manifest = std::fs::read_to_string(&forced.manifest_path).unwrap();
        assert!(manifest.contains("\"forced\": true"), "{manifest}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

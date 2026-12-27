//! Custom-model sideload checks + context-window management for Qumi.
//!
//! PocketPal-style inspiration, Qumi-first: the user may sideload any
//! GGUF model, but Qumi first inspects it against the device specs and
//! warns honestly when it is too much (RAM / storage / context) or when
//! it would leave too little memory room. This crate does **no
//! inference** and never pretends to: it parses the GGUF header,
//! estimates memory, registers the file with a manifest, and manages
//! the context window (chunking + summarize-upward) that Qumi and a
//! small companion LLM share.
//!
//! Std-only, zero dependencies, like the qq brain core.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- GGUF

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelInfo {
    pub path: PathBuf,
    pub file_bytes: u64,
    pub architecture: String,
    pub name: String,
    pub params: u64,
    pub tensor_count: u64,
    /// Dominant tensor type by parameter share, e.g. "Q4_K".
    pub quantization: String,
    /// Estimated on-disk/in-RAM weight bytes from tensor types.
    pub weight_bytes_est: u64,
    pub context_max: u64,
    pub embedding: u64,
    pub layers: u64,
    pub head_count: u64,
    pub head_count_kv: u64,
    pub vocab_size: u64,
}

struct Reader<'a> {
    d: &'a [u8],
    pos: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.d.len() {
            return Err(format!("gguf truncated at {}", self.pos));
        }
        let s = &self.d[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, String> {
        let len = self.u64()? as usize;
        if len > 1_000_000 {
            return Err("gguf string too long".into());
        }
        Ok(String::from_utf8_lossy(self.take(len)?).into_owned())
    }
    /// Skip one metadata value; return it rendered if scalar/string.
    fn value(&mut self, ty: u32, depth: u32) -> Result<Option<String>, String> {
        if depth > 4 {
            return Err("gguf metadata nested too deep".into());
        }
        Ok(match ty {
            0 => Some(self.take(1)?[0].to_string()),
            1 => Some((self.take(1)?[0] as i8).to_string()),
            2 => Some(u16::from_le_bytes(self.take(2)?.try_into().unwrap()).to_string()),
            3 => Some(i16::from_le_bytes(self.take(2)?.try_into().unwrap()).to_string()),
            4 => Some(self.u32()?.to_string()),
            5 => Some((self.u32()? as i32).to_string()),
            6 => Some(f32::from_le_bytes(self.take(4)?.try_into().unwrap()).to_string()),
            7 => Some((self.take(1)?[0] != 0).to_string()),
            8 => Some(self.string()?),
            9 => {
                let elem = self.u32()?;
                let count = self.u64()?;
                if count > 10_000_000 {
                    return Err("gguf array too long".into());
                }
                for _ in 0..count {
                    self.value(elem, depth + 1)?;
                }
                Some(format!("<array {count}>"))
            }
            10 => Some(self.u64()?.to_string()),
            11 => Some((self.u64()? as i64).to_string()),
            12 => Some(f64::from_le_bytes(self.take(8)?.try_into().unwrap()).to_string()),
            other => return Err(format!("gguf unknown metadata type {other}")),
        })
    }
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
pub fn ggml_type_name(ty: u32) -> &'static str {
    match ty {
        0 => "F32", 1 => "F16", 2 => "Q4_0", 3 => "Q4_1", 6 => "Q5_0",
        7 => "Q5_1", 8 => "Q8_0", 10 => "Q2_K", 11 => "Q3_K", 12 => "Q4_K",
        13 => "Q5_K", 14 => "Q6_K", 15 => "Q8_K", 30 => "BF16",
        _ => "unknown",
    }
}

/// Inspect a GGUF file by reading only its header region (<=64 MiB).
pub fn inspect_gguf(path: &Path) -> Result<ModelInfo, String> {
    let file_bytes = fs::metadata(path).map_err(|e| e.to_string())?.len();
    let mut buf = vec![0u8; (file_bytes.min(64 * 1024 * 1024)) as usize];
    {
        use std::io::Read;
        let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
        f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    }
    parse_gguf(&buf, path.to_path_buf(), file_bytes)
}

pub fn parse_gguf(data: &[u8], path: PathBuf, file_bytes: u64) -> Result<ModelInfo, String> {
    let mut r = Reader { d: data, pos: 0 };
    if r.take(4)? != b"GGUF" {
        return Err("not a GGUF file (bad magic) — sideload expects .gguf".into());
    }
    let version = r.u32()?;
    if !(2..=3).contains(&version) {
        return Err(format!("unsupported GGUF version {version}"));
    }
    let tensor_count = r.u64()?;
    let kv_count = r.u64()?;
    if tensor_count > 100_000 || kv_count > 100_000 {
        return Err("gguf counts absurd — refusing".into());
    }
    let mut meta: BTreeMap<String, String> = BTreeMap::new();
    for _ in 0..kv_count {
        let key = r.string()?;
        let ty = r.u32()?;
        if let Some(v) = r.value(ty, 0)? {
            meta.insert(key, v);
        }
    }
    let mut params: u64 = 0;
    let mut weight_bytes: f64 = 0.0;
    let mut by_type: BTreeMap<u32, u64> = BTreeMap::new();
    for _ in 0..tensor_count {
        let _name = r.string()?;
        let n_dims = r.u32()?;
        if n_dims > 8 {
            return Err("gguf tensor dims absurd".into());
        }
        let mut count: u64 = 1;
        for _ in 0..n_dims {
            count = count.checked_mul(r.u64()?).ok_or("gguf tensor size overflow")?;
        }
        let ty = r.u32()?;
        let _offset = r.u64()?;
        params = params.saturating_add(count);
        weight_bytes += count as f64 * bits_per_weight(ty) / 8.0;
        *by_type.entry(ty).or_default() += count;
    }
    let arch = meta.get("general.architecture").cloned().unwrap_or_default();
    let get = |suffix: &str| -> u64 {
        meta.get(&format!("{arch}.{suffix}"))
            .or_else(|| meta.get(suffix))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    let dominant = by_type.iter().max_by_key(|(_, c)| *c).map(|(t, _)| *t).unwrap_or(0);
    Ok(ModelInfo {
        path,
        file_bytes,
        name: meta.get("general.name").cloned().unwrap_or_default(),
        architecture: arch.clone(),
        params,
        tensor_count,
        quantization: ggml_type_name(dominant).to_string(),
        weight_bytes_est: weight_bytes as u64,
        context_max: get("context_length"),
        embedding: get("embedding_length"),
        layers: get("block_count"),
        head_count: get("attention.head_count"),
        head_count_kv: {
            let kv = get("attention.head_count_kv");
            if kv == 0 { get("attention.head_count") } else { kv }
        },
        vocab_size: get("vocab_size"),
    })
}

// ------------------------------------------------------------- estimates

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
pub fn estimate_memory(info: &ModelInfo, context_tokens: u64) -> MemoryEstimate {
    let head_dim = if info.head_count > 0 && info.embedding > 0 {
        (info.embedding / info.head_count).max(1)
    } else {
        64
    };
    let kv_dim = if info.head_count_kv > 0 {
        info.head_count_kv * head_dim
    } else {
        info.embedding.max(512)
    };
    let layers = info.layers.max(1);
    let kv = 2u128 * layers as u128 * kv_dim as u128 * context_tokens as u128 * 2;
    let weights = info.weight_bytes_est.max(info.file_bytes.saturating_sub(1024 * 1024));
    // Runtime buffers / activations / tokenizer / app: honest rough pad.
    let overhead = 192 * 1024 * 1024 + context_tokens * info.embedding.max(512) * 4;
    MemoryEstimate {
        context_tokens,
        weights_bytes: weights,
        kv_cache_bytes: kv as u64,
        runtime_overhead_bytes: overhead,
        total_bytes: weights + kv as u64 + overhead,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Tight,
    TooMuch,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assessment {
    pub verdict: Verdict,
    pub warnings: Vec<String>,
    pub estimate: MemoryEstimate,
    /// Largest context (power-of-two steps) that fits comfortably.
    pub recommended_context: u64,
    pub ram_fraction: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct DeviceSpecs {
    pub ram_bytes: u64,
    pub free_storage_bytes: u64,
}
impl DeviceSpecs {
    pub fn from_gb(ram_gb: f64, free_gb: f64) -> Self {
        Self {
            ram_bytes: (ram_gb * 1e9) as u64,
            free_storage_bytes: (free_gb * 1e9) as u64,
        }
    }
}

pub fn assess(info: &ModelInfo, device: DeviceSpecs, context_tokens: u64) -> Assessment {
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
    if info.file_bytes > device.free_storage_bytes {
        verdict = Verdict::TooMuch;
        warnings.push(format!(
            "model file {:.2} GB does not fit in {:.2} GB free storage",
            gb(info.file_bytes), gb(device.free_storage_bytes)
        ));
    } else if device.free_storage_bytes - info.file_bytes < 1_000_000_000 {
        verdict = Verdict::Tight;
        warnings.push("less than 1 GB storage would remain after sideload".into());
    }
    // RAM: Android + Qumi herself need room too. >90% = too much,
    // >65% = tight (other apps will be killed, generation may swap/OOM).
    let frac = if device.ram_bytes > 0 {
        est.total_bytes as f64 / device.ram_bytes as f64
    } else {
        1.0
    };
    if frac > 0.90 {
        verdict = Verdict::TooMuch;
        warnings.push(format!(
            "needs ~{:.2} GB RAM ({:.0}% of device) — too much, likely OOM",
            gb(est.total_bytes), frac * 100.0
        ));
    } else if frac > 0.65 {
        if verdict == Verdict::Ok { verdict = Verdict::Tight; }
        warnings.push(format!(
            "needs ~{:.2} GB RAM ({:.0}% of device) — tight, close other apps",
            gb(est.total_bytes), frac * 100.0
        ));
    }
    if est.kv_cache_bytes > device.ram_bytes / 4 && device.ram_bytes > 0 {
        warnings.push(format!(
            "context KV cache alone is {:.2} GB — lower the context window",
            gb(est.kv_cache_bytes)
        ));
        if verdict == Verdict::Ok { verdict = Verdict::Tight; }
    }
    if info.params > 0 && info.params < 10_000_000 {
        warnings.push("very small model (<10M params) — expect weak answers".into());
    }
    Assessment {
        verdict,
        warnings,
        recommended_context: recommended_context(info, device),
        ram_fraction: frac,
        estimate: est,
    }
}

/// Largest context in {512,1024,2048,4096,8192,16384,32768} (capped by
/// model max) whose estimate stays under 60% of device RAM.
pub fn recommended_context(info: &ModelInfo, device: DeviceSpecs) -> u64 {
    let cap = if info.context_max > 0 { info.context_max } else { 32768 };
    let mut best = 512;
    for ctx in [512u64, 1024, 2048, 4096, 8192, 16384, 32768] {
        if ctx > cap { break; }
        if estimate_memory(info, ctx).total_bytes as f64 <= device.ram_bytes as f64 * 0.60 {
            best = ctx;
        }
    }
    best.min(cap.max(512))
}

pub fn gb(bytes: u64) -> f64 {
    bytes as f64 / 1e9
}

// -------------------------------------------------------------- sideload

/// Register a sideloaded model into `dir`: assess first, refuse
/// TooMuch unless `force`, copy the file, write a JSON manifest.
/// Returns the manifest path. Copy is real; inference is not claimed.
pub fn sideload(
    src: &Path,
    dir: &Path,
    device: DeviceSpecs,
    context_tokens: u64,
    force: bool,
) -> Result<PathBuf, String> {
    let info = inspect_gguf(src)?;
    let a = assess(&info, device, context_tokens);
    if a.verdict == Verdict::TooMuch && !force {
        return Err(format!(
            "refusing sideload (too much for this device): {}",
            a.warnings.join("; ")
        ));
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let safe: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let dest = dir.join(format!("{safe}.gguf"));
    if src != dest {
        fs::copy(src, &dest).map_err(|e| e.to_string())?;
    }
    let manifest = dir.join(format!("{safe}.model.json"));
    let json = format!(
        "{{\n  \"file\": \"{safe}.gguf\",\n  \"name\": {:?},\n  \"architecture\": {:?},\n  \"params\": {},\n  \"quantization\": {:?},\n  \"file_bytes\": {},\n  \"context_max\": {},\n  \"context_setting\": {},\n  \"recommended_context\": {},\n  \"est_total_ram_bytes\": {},\n  \"verdict\": \"{:?}\",\n  \"warnings\": {:?},\n  \"source\": \"sideload\",\n  \"inference\": \"not run by model-manager; engine decides\"\n}}\n",
        info.name, info.architecture, info.params, info.quantization,
        info.file_bytes, info.context_max, a.estimate.context_tokens,
        a.recommended_context, a.estimate.total_bytes, a.verdict, a.warnings,
    );
    fs::write(&manifest, json).map_err(|e| e.to_string())?;
    Ok(manifest)
}

// --------------------------------------------------------- context window

/// Rough token estimate: ~4 chars/token + per-message overhead.
/// Labelled estimate — a real tokenizer count replaces this when the
/// companion model is loaded.
pub fn estimate_tokens(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4) + 4
}

/// Split text into chunks of at most `max_tokens` (est.), breaking at
/// sentence then word boundaries — Alyshia's chunking principle:
/// hold only active chunks, summarize the rest upward.
pub fn chunk_text(text: &str, max_tokens: u64) -> Vec<String> {
    let max_chars = (max_tokens.max(8) * 4) as usize;
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for sentence in split_sentences(text) {
        if sentence.chars().count() > max_chars {
            if !cur.is_empty() { chunks.push(std::mem::take(&mut cur)); }
            let mut piece = String::new();
            for word in sentence.split_whitespace() {
                if piece.len() + word.len() + 1 > max_chars && !piece.is_empty() {
                    chunks.push(std::mem::take(&mut piece));
                }
                if !piece.is_empty() { piece.push(' '); }
                piece.push_str(word);
            }
            if !piece.is_empty() { cur = piece; }
        } else if cur.len() + sentence.len() > max_chars && !cur.is_empty() {
            chunks.push(std::mem::take(&mut cur));
            cur = sentence;
        } else {
            cur.push_str(&sentence);
        }
    }
    if !cur.trim().is_empty() { chunks.push(cur); }
    chunks
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        cur.push(c);
        if matches!(c, '.' | '!' | '?' | '\n') {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChunkKind {
    Pinned,   // system / identity — never evicted
    Summary,  // summarized-upward older context (level = depth)
    Verbatim, // recent messages, word for word
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContextChunk {
    pub kind: ChunkKind,
    pub level: u32,
    pub role: String,
    pub text: String,
    pub tokens: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContextStats {
    pub budget_tokens: u64,
    pub used_tokens: u64,
    pub reserve_output_tokens: u64,
    pub pinned_chunks: usize,
    pub summary_chunks: usize,
    pub verbatim_chunks: usize,
    pub evictions: u64,
    pub summarizations: u64,
}

/// Context window shared by Qumi's brain and the companion LLM.
///
/// Budget = window − output reserve. Pinned chunks (identity/system)
/// never leave. Recent messages stay verbatim. When over budget, the
/// oldest verbatim chunks are summarized upward into a Summary chunk
/// (extractive: first sentence of each, labelled — Qumi/LLM can later
/// rewrite summaries in her own words; nothing is faked here), and
/// summaries themselves summarize upward again (level 1, 2, …).
#[derive(Debug, Clone)]
pub struct ContextWindow {
    pub window_tokens: u64,
    pub reserve_output_tokens: u64,
    chunks: Vec<ContextChunk>,
    evictions: u64,
    summarizations: u64,
}

impl ContextWindow {
    pub fn new(window_tokens: u64, reserve_output_tokens: u64) -> Self {
        Self {
            window_tokens: window_tokens.max(256),
            reserve_output_tokens: reserve_output_tokens.min(window_tokens / 2),
            chunks: Vec::new(),
            evictions: 0,
            summarizations: 0,
        }
    }
    pub fn budget(&self) -> u64 {
        self.window_tokens - self.reserve_output_tokens
    }
    pub fn used(&self) -> u64 {
        self.chunks.iter().map(|c| c.tokens).sum()
    }
    pub fn pin(&mut self, role: &str, text: &str) {
        self.chunks.insert(0, ContextChunk {
            kind: ChunkKind::Pinned, level: 0, role: role.into(),
            text: text.into(), tokens: estimate_tokens(text),
        });
        self.enforce();
    }
    /// Push a message; long messages are chunked first.
    pub fn push(&mut self, role: &str, text: &str) {
        let chunk_cap = (self.budget() / 4).max(64);
        for piece in chunk_text(text, chunk_cap) {
            self.chunks.push(ContextChunk {
                kind: ChunkKind::Verbatim, level: 0, role: role.into(),
                tokens: estimate_tokens(&piece), text: piece,
            });
        }
        self.enforce();
    }
    fn enforce(&mut self) {
        // Summarize oldest non-pinned until within budget. Keep at
        // least the newest 2 verbatim chunks verbatim if possible.
        let mut guard = 0;
        while self.used() > self.budget() && guard < 10_000 {
            guard += 1;
            let verbatim: Vec<usize> = self.chunks.iter().enumerate()
                .filter(|(_, c)| c.kind == ChunkKind::Verbatim).map(|(i, _)| i).collect();
            if verbatim.len() > 2 {
                // Oldest half of verbatim (at least 2) -> one summary.
                let take = (verbatim.len() / 2).max(2).min(verbatim.len() - 2);
                let idx: Vec<usize> = verbatim[..take].to_vec();
                self.summarize(&idx, 1);
                continue;
            }
            let summaries: Vec<usize> = self.chunks.iter().enumerate()
                .filter(|(_, c)| c.kind == ChunkKind::Summary).map(|(i, _)| i).collect();
            if summaries.len() >= 2 {
                let level = summaries.iter().map(|&i| self.chunks[i].level).max().unwrap_or(1) + 1;
                self.summarize(&summaries[..summaries.len().min(4)], level);
                continue;
            }
            // Last resort: drop oldest summary, then oldest verbatim.
            if let Some(&i) = summaries.first().or_else(|| verbatim.first()) {
                self.chunks.remove(i);
                self.evictions += 1;
                continue;
            }
            break; // only pinned left; pinned is never evicted
        }
    }
    fn summarize(&mut self, idx: &[usize], level: u32) {
        // Extractive summary: first sentence of each chunk, labelled.
        let mut parts = Vec::new();
        for &i in idx {
            let c = &self.chunks[i];
            let first = split_sentences(&c.text).into_iter().next().unwrap_or_default();
            let first = first.trim();
            if !first.is_empty() {
                parts.push(format!("{}: {}", c.role, first));
            }
        }
        let text = format!("[summary L{level}] {}", parts.join(" "));
        let insert_at = idx[0];
        for &i in idx.iter().rev() {
            self.chunks.remove(i);
        }
        self.chunks.insert(insert_at.min(self.chunks.len()), ContextChunk {
            kind: ChunkKind::Summary, level, role: "summary".into(),
            tokens: estimate_tokens(&text), text,
        });
        self.summarizations += 1;
    }
    pub fn chunks(&self) -> &[ContextChunk] {
        &self.chunks
    }
    /// Render as role/text pairs in window order for the engine.
    pub fn render(&self) -> Vec<(String, String)> {
        self.chunks.iter().map(|c| (c.role.clone(), c.text.clone())).collect()
    }
    pub fn stats(&self) -> ContextStats {
        ContextStats {
            budget_tokens: self.budget(),
            used_tokens: self.used(),
            reserve_output_tokens: self.reserve_output_tokens,
            pinned_chunks: self.chunks.iter().filter(|c| c.kind == ChunkKind::Pinned).count(),
            summary_chunks: self.chunks.iter().filter(|c| c.kind == ChunkKind::Summary).count(),
            verbatim_chunks: self.chunks.iter().filter(|c| c.kind == ChunkKind::Verbatim).count(),
            evictions: self.evictions,
            summarizations: self.summarizations,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_gguf() -> Vec<u8> {
        // llama-ish: 2 layers, emb 512, heads 8, kv 2, ctx 4096,
        // tensors: token_embd 1000x512 Q4_K, blk weights.
        let mut out = Vec::new();
        out.extend_from_slice(b"GGUF");
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&2u64.to_le_bytes()); // tensors
        let kv: Vec<(&str, u32, Vec<u8>)> = vec![
            ("general.architecture", 8, s("llama")),
            ("general.name", 8, s("smol-test")),
            ("llama.context_length", 4, 4096u32.to_le_bytes().to_vec()),
            ("llama.embedding_length", 4, 512u32.to_le_bytes().to_vec()),
            ("llama.block_count", 4, 2u32.to_le_bytes().to_vec()),
            ("llama.attention.head_count", 4, 8u32.to_le_bytes().to_vec()),
            ("llama.attention.head_count_kv", 4, 2u32.to_le_bytes().to_vec()),
        ];
        out.extend_from_slice(&(kv.len() as u64).to_le_bytes());
        for (k, ty, v) in kv {
            out.extend_from_slice(&s(k));
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&v);
        }
        for (name, dims, ty) in [("token_embd.weight", vec![512u64, 1000], 12u32),
                                 ("blk.0.attn_q.weight", vec![512, 512], 12)] {
            out.extend_from_slice(&s(name));
            out.extend_from_slice(&(dims.len() as u32).to_le_bytes());
            for d in dims { out.extend_from_slice(&d.to_le_bytes()); }
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&0u64.to_le_bytes());
        }
        fn s(v: &str) -> Vec<u8> {
            let mut b = (v.len() as u64).to_le_bytes().to_vec();
            b.extend_from_slice(v.as_bytes());
            b
        }
        out
    }

    #[test]
    fn parses_and_estimates() {
        let data = synthetic_gguf();
        let info = parse_gguf(&data, "x.gguf".into(), 400_000).unwrap();
        assert_eq!(info.architecture, "llama");
        assert_eq!(info.context_max, 4096);
        assert_eq!(info.params, 512_000 + 262_144);
        assert_eq!(info.quantization, "Q4_K");
        let est = estimate_memory(&info, 4096);
        // KV: 2 * 2 layers * (2 kv heads*64) * 4096 * 2B = 4 MiB
        assert_eq!(est.kv_cache_bytes, 4 * 1024 * 1024);
        assert!(est.total_bytes > est.kv_cache_bytes);
    }

    #[test]
    fn warns_too_much_and_recommends_context() {
        let data = synthetic_gguf();
        let mut info = parse_gguf(&data, "x.gguf".into(), 3_500_000_000).unwrap();
        info.weight_bytes_est = 3_400_000_000;
        let phone = DeviceSpecs::from_gb(4.0, 8.0);
        let a = assess(&info, phone, 4096);
        assert_eq!(a.verdict, Verdict::TooMuch);
        assert!(a.warnings.iter().any(|w| w.contains("RAM")));
        // Storage too small:
        let a2 = assess(&info, DeviceSpecs::from_gb(16.0, 2.0), 512);
        assert_eq!(a2.verdict, Verdict::TooMuch);
        assert!(a2.warnings.iter().any(|w| w.contains("storage")));
        // Context clamp:
        let a3 = assess(&info, DeviceSpecs::from_gb(16.0, 64.0), 999_999);
        assert_eq!(a3.estimate.context_tokens, 4096);
        assert!(a3.recommended_context <= 4096);
    }

    #[test]
    fn context_window_summarizes_upward_and_pins() {
        let mut w = ContextWindow::new(1024, 256);
        w.pin("system", "You are Qumi. Be kind.");
        for i in 0..60 {
            w.push("user", &format!("Message {i} about topic {i}. It has a second sentence with more detail here."));
            w.push("qumi", &format!("Reply {i}. I learned something new about topic {i} today."));
        }
        let st = w.stats();
        assert!(st.used_tokens <= st.budget_tokens, "{st:?}");
        assert_eq!(st.pinned_chunks, 1);
        assert!(st.summary_chunks >= 1, "{st:?}");
        assert!(st.summarizations >= 1);
        // Newest message still verbatim:
        assert!(w.render().iter().any(|(_, t)| t.contains("Reply 59")));
        // Pinned first:
        assert_eq!(w.chunks()[0].kind, ChunkKind::Pinned);
    }

    #[test]
    fn chunking_respects_cap() {
        let text = "Word ".repeat(2000);
        let chunks = chunk_text(&text, 64);
        assert!(chunks.len() > 4);
        for c in &chunks {
            assert!(estimate_tokens(c) <= 80, "{}", estimate_tokens(c));
        }
    }

    #[test]
    fn sideload_refuses_too_much_and_registers_ok() {
        let dir = std::env::temp_dir().join("qumi-model-manager-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("smol test.gguf");
        fs::write(&src, synthetic_gguf()).unwrap();
        let out = dir.join("models");
        // Tiny free storage -> refuse without force.
        assert!(sideload(&src, &out, DeviceSpecs::from_gb(4.0, 0.0), 2048, false).is_err());
        let manifest = sideload(&src, &out, DeviceSpecs::from_gb(4.0, 8.0), 2048, false).unwrap();
        assert!(manifest.exists());
        assert!(out.join("smol-test.gguf").exists());
        let text = fs::read_to_string(&manifest).unwrap();
        assert!(text.contains("\"source\": \"sideload\""));
        assert!(text.contains("recommended_context"));
    }
}

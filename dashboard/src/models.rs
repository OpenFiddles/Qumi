//! Models section: sideloaded open-weight models, honestly assessed.
//!
//! What this does, for real:
//! - Lists models from the models dir: qq registry entries
//!   (`<models>/<name>/model.txt` manifest + model file, the layout
//!   `qq model add/pull` writes under `qq.agent/models/`), plus loose
//!   `.gguf` / `.gguf.quChunk` files dropped straight into the models
//!   dir (sideloaded, no manifest — labelled as such).
//! - Parses GGUF *headers* (magic/version/metadata/tensor table) with a
//!   seek-based reader: vocab/merges arrays are counted and skipped,
//!   never loaded, and weights are never read. Bounded counts/lengths
//!   so a hostile or corrupt file cannot make the dashboard allocate
//!   wildly.
//! - Assesses memory fit as Ok / Tight / TooMuch against host RAM
//!   (`/proc/meminfo` on Linux/Android) or a caller-supplied
//!   `ram_bytes` override (e.g. the phone the model would run on).
//!   The estimate is for Qumi's own qq runner, which dequantizes
//!   weights to f32 — so a big quantized model can be TooMuch here
//!   even if a mmap-style runner elsewhere could squeeze it in. That
//!   is said in the reasons, not hidden. No RAM known = `Unknown`,
//!   never a guessed verdict.
//! - Reports whether qq's tiny pure-Rust llama inference could run it
//!   at all (same caps qq enforces: llama arch, dim <= 1024,
//!   layers <= 32, vocab <= 65536, params <= 48M, supported tensor
//!   types), with the refusing reasons named.
//!
//! It does not download, select, or run models — listing, header
//! facts, and the fit check only. Selection/generation stay with qq.

use crate::{json_escape, safe_join};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// qq tiny-inference caps (mirrored from qq's model module; if qq's
/// caps move, move these too — the dashboard must not promise a run
/// qq would refuse).
pub const QQ_MAX_DIM: u64 = 1024;
pub const QQ_MAX_LAYERS: u64 = 32;
pub const QQ_MAX_VOCAB: u64 = 65_536;
pub const QQ_MAX_PARAMS: u64 = 48_000_000;
/// Tensor types qq can dequantize: F32 F16 Q4_0 Q4_1 Q5_0 Q5_1 Q8_0
/// Q4_K Q5_K Q6_K.
pub const QQ_SUPPORTED_TYPES: [u32; 10] = [0, 1, 2, 3, 6, 7, 8, 12, 13, 14];

const MAX_MODELS_LISTED: usize = 500;
const MAX_METADATA_ENTRIES: u64 = 10_000;
const MAX_TENSORS: u64 = 100_000;
const MAX_ARRAY_ITEMS: u64 = 2_000_000;
const MAX_STRING_BYTES: u64 = 16 * 1024 * 1024;
const MAX_KEY_BYTES: u64 = 4096;
const DISPLAY_VALUE_CHARS: usize = 200;
const RUNTIME_ALLOWANCE_BYTES: u64 = 256 * 1024 * 1024;

// ------------------------------------------------------------------ RAM

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RamInfo {
    pub total_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
    /// Where the numbers came from ("/proc/meminfo", override, …).
    pub source: String,
}

impl RamInfo {
    pub fn unknown() -> Self {
        Self {
            total_bytes: None,
            available_bytes: None,
            source: "unknown (no /proc/meminfo on this host; pass ram_bytes)".into(),
        }
    }
    pub fn from_override(bytes: u64) -> Self {
        Self {
            total_bytes: Some(bytes),
            available_bytes: None,
            source: "request ram_bytes override".into(),
        }
    }
    /// Budget the fit is judged against: available if known, else total.
    pub fn budget_bytes(&self) -> Option<u64> {
        self.available_bytes.or(self.total_bytes).filter(|b| *b > 0)
    }
}

/// Parse MemTotal/MemAvailable (kB) out of /proc/meminfo text.
pub fn parse_meminfo(text: &str) -> (Option<u64>, Option<u64>) {
    let get = |key: &str| {
        text.lines().find_map(|l| {
            let rest = l.strip_prefix(key)?.strip_prefix(':')?;
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            kb.checked_mul(1024)
        })
    };
    (get("MemTotal"), get("MemAvailable"))
}

pub fn host_ram() -> RamInfo {
    match fs::read_to_string("/proc/meminfo") {
        Ok(text) => {
            let (total_bytes, available_bytes) = parse_meminfo(&text);
            if total_bytes.is_some() {
                RamInfo {
                    total_bytes,
                    available_bytes,
                    source: "/proc/meminfo (dashboard host)".into(),
                }
            } else {
                RamInfo::unknown()
            }
        }
        Err(_) => RamInfo::unknown(),
    }
}

// ------------------------------------------------------------ GGUF facts

#[derive(Clone, Debug, PartialEq)]
pub struct GgufFacts {
    pub version: u32,
    pub tensor_count: u64,
    pub metadata_count: u64,
    pub header_bytes: u64,
    pub alignment: u64,
    pub data_offset: u64,
    pub architecture: Option<String>,
    pub name: Option<String>,
    pub context_length: Option<u64>,
    pub embedding_length: Option<u64>,
    pub block_count: Option<u64>,
    pub head_count: Option<u64>,
    pub feed_forward_length: Option<u64>,
    pub vocab_size: Option<u64>,
    pub merges_count: Option<u64>,
    pub total_params: u64,
    pub params_overflow: bool,
    /// (ggml type name, tensor count), sorted by name.
    pub tensor_types: Vec<(String, u64)>,
    /// First few tensors: (name, dims, type name).
    pub tensor_sample: Vec<(String, Vec<u64>, String)>,
    /// First metadata entries for display (values truncated).
    pub metadata_sample: Vec<(String, String)>,
}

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

/// Seek-based bounded reader: large strings/arrays are skipped with
/// `seek`, so inspecting a multi-GB model reads only its header fields.
struct Reader {
    file: fs::File,
    pos: u64,
    len: u64,
}

impl Reader {
    fn take(&mut self, n: u64) -> Result<Vec<u8>, String> {
        if n > self.len.saturating_sub(self.pos) {
            return Err(format!("gguf truncated at byte {}", self.pos));
        }
        let mut buf = vec![0u8; n as usize];
        self.file
            .read_exact(&mut buf)
            .map_err(|e| format!("gguf read failed at byte {}: {e}", self.pos))?;
        self.pos += n;
        Ok(buf)
    }
    fn skip(&mut self, n: u64) -> Result<(), String> {
        if n > self.len.saturating_sub(self.pos) {
            return Err(format!("gguf truncated at byte {}", self.pos));
        }
        self.file
            .seek(SeekFrom::Current(n as i64))
            .map_err(|e| format!("gguf seek failed at byte {}: {e}", self.pos))?;
        self.pos += n;
        Ok(())
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    /// Read a GGUF string, keeping at most `keep` bytes (rest skipped).
    fn string_truncated(&mut self, keep: u64) -> Result<String, String> {
        let len = self.u64()?;
        if len > MAX_STRING_BYTES {
            return Err(format!("gguf string too long ({len})"));
        }
        let kept = len.min(keep);
        let bytes = self.take(kept)?;
        self.skip(len - kept)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
    fn key(&mut self) -> Result<String, String> {
        let len = self.u64()?;
        if len > MAX_KEY_BYTES {
            return Err(format!("gguf key/name too long ({len})"));
        }
        let bytes = self.take(len)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
    /// Skip/read one metadata value. Returns (display text, array count).
    fn value(&mut self, value_type: u32, depth: usize) -> Result<(String, Option<u64>), String> {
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
            8 => scalar(self.string_truncated(DISPLAY_VALUE_CHARS as u64)?),
            9 => {
                let elem_type = self.u32()?;
                let count = self.u64()?;
                if count > MAX_ARRAY_ITEMS {
                    return Err(format!("gguf array too long ({count})"));
                }
                // Count and skip: vocab/merges are never materialised.
                for _ in 0..count {
                    self.value(elem_type, depth + 1)?;
                }
                (format!("[{count} items]"), Some(count))
            }
            10 => scalar(self.u64()?.to_string()),
            11 => scalar((self.u64()? as i64).to_string()),
            12 => scalar(f64::from_bits(self.u64()?).to_string()),
            other => return Err(format!("gguf unknown metadata value type {other}")),
        })
    }
}

/// Inspect a GGUF file's header facts. Reads/skips header fields only;
/// tensor weights are never touched.
pub fn inspect_gguf(path: &Path) -> Result<GgufFacts, String> {
    let file = fs::File::open(path).map_err(|e| format!("cannot open model file: {e}"))?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut r = Reader { file, pos: 0, len };
    if r.take(4)? != b"GGUF" {
        return Err("not a GGUF file (bad magic)".into());
    }
    let version = r.u32()?;
    if !(1..=3).contains(&version) {
        return Err(format!("unsupported GGUF version {version}"));
    }
    let tensor_count = r.u64()?;
    let metadata_count = r.u64()?;
    if tensor_count > MAX_TENSORS || metadata_count > MAX_METADATA_ENTRIES {
        return Err("gguf counts absurd — refusing".into());
    }

    let mut wanted: BTreeMap<String, String> = BTreeMap::new();
    let mut metadata_sample = Vec::new();
    let mut vocab_size = None;
    let mut merges_count = None;
    let mut alignment = 32u64;
    for _ in 0..metadata_count {
        let key = r.key()?;
        let value_type = r.u32()?;
        let (value, array_count) = r.value(value_type, 0)?;
        match key.as_str() {
            "tokenizer.ggml.tokens" => vocab_size = array_count,
            "tokenizer.ggml.merges" => merges_count = array_count,
            "general.alignment" => {
                if let Ok(a) = value.parse::<u64>() {
                    if (1..=4096).contains(&a) {
                        alignment = a;
                    }
                }
            }
            _ => {}
        }
        // Keep the keys the facts/assessment need, wherever they sit;
        // architecture-prefixed dims are captured by suffix.
        let keep = key.starts_with("general.")
            || key == "tokenizer.ggml.model"
            || [
                ".context_length",
                ".embedding_length",
                ".block_count",
                ".attention.head_count",
                ".feed_forward_length",
                ".vocab_size",
            ]
            .iter()
            .any(|suffix| key.ends_with(suffix));
        if keep {
            wanted.entry(key.clone()).or_insert_with(|| value.clone());
        }
        if metadata_sample.len() < 24 {
            let shown: String = value.chars().take(DISPLAY_VALUE_CHARS).collect();
            metadata_sample.push((key, shown));
        }
    }

    let mut total_params: u64 = 0;
    let mut params_overflow = false;
    let mut type_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut tensor_sample = Vec::new();
    for _ in 0..tensor_count {
        let name = r.key()?;
        let n_dims = r.u32()?;
        if n_dims > 8 {
            return Err(format!("gguf tensor {name} has {n_dims} dims"));
        }
        let mut dims = Vec::new();
        for _ in 0..n_dims {
            dims.push(r.u64()?);
        }
        let ggml_type = r.u32()?;
        let _offset = r.u64()?;
        match dims.iter().try_fold(1u64, |acc, d| acc.checked_mul(*d)) {
            Some(p) => match total_params.checked_add(p) {
                Some(sum) => total_params = sum,
                None => {
                    total_params = u64::MAX;
                    params_overflow = true;
                }
            },
            None => {
                total_params = u64::MAX;
                params_overflow = true;
            }
        }
        *type_counts.entry(ggml_type_name(ggml_type).to_string()).or_insert(0) += 1;
        if tensor_sample.len() < 12 {
            tensor_sample.push((name, dims, ggml_type_name(ggml_type).to_string()));
        }
    }

    let header_bytes = r.pos;
    let data_offset = header_bytes.div_ceil(alignment) * alignment;
    let architecture = wanted.get("general.architecture").cloned();
    let dim = |suffix: &str| -> Option<u64> {
        // Prefer "<arch><suffix>", fall back to any captured suffix key.
        if let Some(arch) = &architecture {
            if let Some(v) = wanted.get(&format!("{arch}{suffix}")) {
                return v.parse().ok();
            }
        }
        wanted
            .iter()
            .find(|(k, _)| k.ends_with(suffix))
            .and_then(|(_, v)| v.parse().ok())
    };
    if vocab_size.is_none() {
        vocab_size = dim(".vocab_size");
    }
    let facts = GgufFacts {
        version,
        tensor_count,
        metadata_count,
        header_bytes,
        alignment,
        data_offset,
        name: wanted.get("general.name").cloned(),
        context_length: dim(".context_length"),
        embedding_length: dim(".embedding_length"),
        block_count: dim(".block_count"),
        head_count: dim(".attention.head_count"),
        feed_forward_length: dim(".feed_forward_length"),
        architecture,
        vocab_size,
        merges_count,
        total_params,
        params_overflow,
        tensor_types: type_counts.into_iter().collect(),
        tensor_sample,
        metadata_sample,
    };
    Ok(facts)
}

// ------------------------------------------------------------- assessment

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Ok,
    Tight,
    TooMuch,
    Unknown,
}

impl Fit {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ok => "Ok",
            Self::Tight => "Tight",
            Self::TooMuch => "TooMuch",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assessment {
    pub fit: Fit,
    /// Estimated runtime bytes for Qumi's qq runner (see module docs).
    pub estimated_bytes: u64,
    pub budget_bytes: Option<u64>,
    pub reasons: Vec<String>,
    /// Some(true/false) when header facts exist, None when they don't.
    pub qq_runnable: Option<bool>,
    pub qq_reasons: Vec<String>,
}

/// Why qq's tiny inference would refuse this model (empty = runnable).
pub fn qq_refusal_reasons(facts: &GgufFacts) -> Vec<String> {
    let mut reasons = Vec::new();
    match facts.architecture.as_deref() {
        Some("llama") => {}
        Some(other) => reasons.push(format!(
            "architecture is {other}, qq tiny inference is llama-only"
        )),
        None => reasons.push("no general.architecture in header".into()),
    }
    match facts.embedding_length {
        Some(d) if d <= QQ_MAX_DIM => {}
        Some(d) => reasons.push(format!("embedding_length {d} > qq cap {QQ_MAX_DIM}")),
        None => reasons.push("no embedding_length in header".into()),
    }
    match facts.block_count {
        Some(n) if n <= QQ_MAX_LAYERS => {}
        Some(n) => reasons.push(format!("block_count {n} > qq cap {QQ_MAX_LAYERS}")),
        None => reasons.push("no block_count in header".into()),
    }
    match facts.vocab_size {
        Some(n) if n <= QQ_MAX_VOCAB => {}
        Some(n) => reasons.push(format!("vocab {n} > qq cap {QQ_MAX_VOCAB}")),
        None => reasons.push("no tokenizer vocab in header".into()),
    }
    if facts.params_overflow || facts.total_params > QQ_MAX_PARAMS {
        reasons.push(format!(
            "total params {} > qq cap {QQ_MAX_PARAMS}",
            facts.total_params
        ));
    }
    for (type_name, _) in &facts.tensor_types {
        let supported = QQ_SUPPORTED_TYPES
            .iter()
            .any(|t| ggml_type_name(*t) == type_name.as_str());
        if !supported {
            reasons.push(format!("tensor type {type_name} is not dequantized by qq"));
        }
    }
    reasons
}

/// Ok / Tight / TooMuch for running `file_bytes` (with header `facts`
/// when known) within `ram`. Thresholds, against the RAM budget
/// (available if known, else total): Ok <= 60%, Tight <= 90%,
/// TooMuch above that. The estimate is the larger of stored-weights
/// + 25% + runtime allowance and dequantized-f32 weights (qq's path).
pub fn assess(file_bytes: u64, facts: Option<&GgufFacts>, ram: &RamInfo) -> Assessment {
    let stored_estimate = file_bytes
        .saturating_add(file_bytes / 4)
        .saturating_add(RUNTIME_ALLOWANCE_BYTES);
    let mut estimated_bytes = stored_estimate;
    let mut reasons = Vec::new();
    if let Some(f) = facts {
        if !f.params_overflow && f.total_params > 0 {
            let dequantized = f
                .total_params
                .saturating_mul(4)
                .saturating_add(RUNTIME_ALLOWANCE_BYTES / 4);
            if dequantized > estimated_bytes {
                estimated_bytes = dequantized;
                reasons.push(format!(
                    "estimate uses dequantized f32 weights ({} params x 4 B): \
                     qq dequantizes, so this can be TooMuch here even if a \
                     mmap-style runner elsewhere could fit the stored file",
                    f.total_params
                ));
            }
        }
    }
    let (qq_runnable, qq_reasons) = match facts {
        Some(f) => {
            let r = qq_refusal_reasons(f);
            (Some(r.is_empty()), r)
        }
        None => (None, vec!["no GGUF header facts to judge qq runnability".into()]),
    };
    let budget_bytes = ram.budget_bytes();
    let fit = match budget_bytes {
        None => {
            reasons.push(format!(
                "RAM unknown ({}), so no fit verdict — pass ram_bytes for the target device",
                ram.source
            ));
            Fit::Unknown
        }
        Some(budget) => {
            let est = estimated_bytes as u128;
            let budget128 = budget as u128;
            let fit = if est * 100 <= budget128 * 60 {
                Fit::Ok
            } else if est * 100 <= budget128 * 90 {
                Fit::Tight
            } else {
                Fit::TooMuch
            };
            reasons.push(format!(
                "estimated {estimated_bytes} B vs RAM budget {budget} B ({}): \
                 Ok <= 60% of budget, Tight <= 90%, TooMuch above",
                ram.source
            ));
            fit
        }
    };
    Assessment {
        fit,
        estimated_bytes,
        budget_bytes,
        reasons,
        qq_runnable,
        qq_reasons,
    }
}

// ---------------------------------------------------------------- listing

#[derive(Clone, Debug)]
pub struct ModelEntry {
    pub name: String,
    pub source: String,
    pub file: String,
    /// Actual bytes on disk (0 when the file is missing).
    pub bytes: u64,
    /// Bytes the manifest claims, when a manifest exists.
    pub manifest_bytes: Option<u64>,
    pub compressed: bool,
    pub license: String,
    pub manifest_present: bool,
    pub file_present: bool,
    pub facts: Option<GgufFacts>,
    pub gguf_error: Option<String>,
    pub assessment: Assessment,
}

/// Where sideloaded models live. An explicit config wins; otherwise
/// the first existing of `<data_dir>/qq.agent/models` (qq's registry
/// layout) and `<data_dir>/models`; if neither exists yet, the qq
/// layout path is reported so the UI can say where models would go.
pub fn resolve_models_dir(data_dir: &Path, explicit: Option<&Path>) -> PathBuf {
    if let Some(dir) = explicit {
        return dir.to_path_buf();
    }
    let qq_layout = data_dir.join("qq.agent").join("models");
    if qq_layout.is_dir() {
        return qq_layout;
    }
    let plain = data_dir.join("models");
    if plain.is_dir() {
        return plain;
    }
    qq_layout
}

fn is_model_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".gguf") || lower.ends_with(".gguf.quchunk")
}

fn finish_entry(
    mut entry: ModelEntry,
    path: Option<PathBuf>,
    ram: &RamInfo,
) -> ModelEntry {
    if let Some(path) = &path {
        if let Ok(meta) = fs::metadata(path) {
            if meta.is_file() {
                entry.file_present = true;
                entry.bytes = meta.len();
            }
        }
    }
    if entry.file_present && !entry.compressed && entry.file.to_ascii_lowercase().ends_with(".gguf") {
        match path.as_deref().map(inspect_gguf) {
            Some(Ok(facts)) => entry.facts = Some(facts),
            Some(Err(e)) => entry.gguf_error = Some(e),
            None => {}
        }
    } else if entry.compressed {
        entry.gguf_error = Some(
            "chunk-compressed (.quChunk): header facts need decompression first (qq does that when the model is selected)".into(),
        );
    }
    let judged_bytes = if entry.file_present {
        entry.bytes
    } else {
        entry.manifest_bytes.unwrap_or(0)
    };
    entry.assessment = assess(judged_bytes, entry.facts.as_ref(), ram);
    if !entry.file_present {
        entry.assessment.fit = Fit::Unknown;
        entry
            .assessment
            .reasons
            .push("model file is missing on disk, so no fit verdict".into());
    }
    entry
}

fn blank_entry(name: String, source: String, file: String) -> ModelEntry {
    ModelEntry {
        name,
        source,
        file,
        bytes: 0,
        manifest_bytes: None,
        compressed: false,
        license: String::new(),
        manifest_present: false,
        file_present: false,
        facts: None,
        gguf_error: None,
        assessment: assess(0, None, &RamInfo::unknown()),
    }
}

/// List sideloaded models in `models_dir` (registry manifests + loose
/// files). Missing dir = empty list, honestly; the caller reports the
/// dir and whether it exists.
pub fn list_models(models_dir: &Path, ram: &RamInfo) -> Vec<ModelEntry> {
    let mut out: Vec<ModelEntry> = Vec::new();
    let Ok(read) = fs::read_dir(models_dir) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if out.len() >= MAX_MODELS_LISTED {
            break;
        }
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if path.is_dir() {
            let manifest_path = path.join("model.txt");
            if let Ok(text) = fs::read_to_string(&manifest_path) {
                let get = |k: &str| {
                    text.lines()
                        .find_map(|l| l.strip_prefix(&format!("{k}=")))
                        .unwrap_or("")
                        .trim()
                        .to_string()
                };
                let name = {
                    let n = get("name");
                    if n.is_empty() { file_name.clone() } else { n }
                };
                let file = get("file");
                let mut entry = blank_entry(name, get("source"), file.clone());
                entry.manifest_present = true;
                entry.manifest_bytes = get("bytes").parse().ok();
                entry.compressed =
                    get("compressed") == "true" || file.to_ascii_lowercase().ends_with(".quchunk");
                entry.license = get("license");
                // Manifest file names stay inside the entry dir:
                // a crafted model.txt must not point the header
                // reader at arbitrary paths.
                let resolved = if file.is_empty() {
                    entry.gguf_error = Some("manifest names no model file".into());
                    None
                } else {
                    match safe_join(&path, &file) {
                        Ok(p) => Some(p),
                        Err(e) => {
                            entry.gguf_error =
                                Some(format!("manifest file path rejected: {e}"));
                            None
                        }
                    }
                };
                out.push(finish_entry(entry, resolved, ram));
            } else if let Ok(inner) = fs::read_dir(&path) {
                // Sideloaded folder without a manifest: list its
                // model files, labelled as manifest-less.
                let mut inner_paths: Vec<PathBuf> =
                    inner.flatten().map(|e| e.path()).collect();
                inner_paths.sort();
                for inner_path in inner_paths {
                    if out.len() >= MAX_MODELS_LISTED {
                        break;
                    }
                    let inner_name = inner_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if inner_path.is_file() && is_model_file(&inner_name) {
                        let mut entry = blank_entry(
                            file_name.clone(),
                            "sideloaded folder (no manifest)".into(),
                            inner_name.clone(),
                        );
                        entry.compressed =
                            inner_name.to_ascii_lowercase().ends_with(".quchunk");
                        out.push(finish_entry(entry, Some(inner_path), ram));
                    }
                }
            }
        } else if path.is_file() && is_model_file(&file_name) {
            let stem = file_name
                .trim_end_matches(".quChunk")
                .trim_end_matches(".gguf")
                .to_string();
            let mut entry = blank_entry(
                stem,
                "sideloaded file (no manifest)".into(),
                file_name.clone(),
            );
            entry.compressed = file_name.to_ascii_lowercase().ends_with(".quchunk");
            out.push(finish_entry(entry, Some(path), ram));
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.file.cmp(&b.file)));
    out
}

// -------------------------------------------------------------- path check

#[derive(Debug)]
pub struct PathCheck {
    pub path: PathBuf,
    pub file_bytes: u64,
    pub facts: GgufFacts,
    pub assessment: Assessment,
}

/// Check one `.gguf` path (absolute, or relative to `data_dir`) before
/// sideloading it. Auth is the caller's job (the dashboard token gate
/// runs before this route, like every other API route). Only the
/// header is read; only `.gguf` regular files are accepted.
pub fn check_path(
    data_dir: &Path,
    raw_path: &str,
    ram: &RamInfo,
) -> Result<PathCheck, (u16, String)> {
    let raw = raw_path.trim();
    if raw.is_empty() || raw.contains('\0') {
        return Err((400, "path required".into()));
    }
    let lower = raw.to_ascii_lowercase();
    if lower.ends_with(".quchunk") {
        return Err((
            400,
            "chunk-compressed model: header check needs the plain .gguf (qq decompresses .quChunk when selected)".into(),
        ));
    }
    if !lower.ends_with(".gguf") {
        return Err((400, "path must name a .gguf file".into()));
    }
    let given = Path::new(raw);
    let path = if given.is_absolute() {
        given.to_path_buf()
    } else {
        data_dir.join(given)
    };
    let meta = fs::metadata(&path).map_err(|_| {
        (
            404,
            format!(
                "model file not found: {} (relative paths resolve from the dashboard data dir)",
                path.display()
            ),
        )
    })?;
    if !meta.is_file() {
        return Err((400, "path is not a regular file".into()));
    }
    let facts = inspect_gguf(&path).map_err(|e| (400, e))?;
    let assessment = assess(meta.len(), Some(&facts), ram);
    Ok(PathCheck {
        path,
        file_bytes: meta.len(),
        facts,
        assessment,
    })
}

// ------------------------------------------------------------------- JSON

fn opt_u64(v: Option<u64>) -> String {
    v.map(|n| n.to_string()).unwrap_or_else(|| "null".into())
}
fn opt_str(v: &Option<String>) -> String {
    v.as_ref()
        .map(|s| format!("\"{}\"", json_escape(s)))
        .unwrap_or_else(|| "null".into())
}
fn str_array(items: &[String]) -> String {
    let inner: Vec<String> = items
        .iter()
        .map(|s| format!("\"{}\"", json_escape(s)))
        .collect();
    format!("[{}]", inner.join(","))
}

pub fn facts_json(f: &GgufFacts) -> String {
    let types: Vec<String> = f
        .tensor_types
        .iter()
        .map(|(name, count)| {
            format!("{{\"type\":\"{}\",\"tensors\":{count}}}", json_escape(name))
        })
        .collect();
    let sample: Vec<String> = f
        .tensor_sample
        .iter()
        .map(|(name, dims, ty)| {
            let dims: Vec<String> = dims.iter().map(|d| d.to_string()).collect();
            format!(
                "{{\"name\":\"{}\",\"dims\":[{}],\"type\":\"{}\"}}",
                json_escape(name),
                dims.join(","),
                json_escape(ty)
            )
        })
        .collect();
    let metadata: Vec<String> = f
        .metadata_sample
        .iter()
        .map(|(k, v)| {
            format!(
                "{{\"key\":\"{}\",\"value\":\"{}\"}}",
                json_escape(k),
                json_escape(v)
            )
        })
        .collect();
    format!(
        "{{\"version\":{},\"tensor_count\":{},\"metadata_count\":{},\
         \"header_bytes\":{},\"alignment\":{},\"data_offset\":{},\
         \"architecture\":{},\"name\":{},\"context_length\":{},\
         \"embedding_length\":{},\"block_count\":{},\"head_count\":{},\
         \"feed_forward_length\":{},\"vocab_size\":{},\"merges_count\":{},\
         \"total_params\":{},\"params_overflow\":{},\
         \"tensor_types\":[{}],\"tensor_sample\":[{}],\"metadata_sample\":[{}]}}",
        f.version,
        f.tensor_count,
        f.metadata_count,
        f.header_bytes,
        f.alignment,
        f.data_offset,
        opt_str(&f.architecture),
        opt_str(&f.name),
        opt_u64(f.context_length),
        opt_u64(f.embedding_length),
        opt_u64(f.block_count),
        opt_u64(f.head_count),
        opt_u64(f.feed_forward_length),
        opt_u64(f.vocab_size),
        opt_u64(f.merges_count),
        f.total_params,
        f.params_overflow,
        types.join(","),
        sample.join(","),
        metadata.join(",")
    )
}

pub fn assessment_json(a: &Assessment) -> String {
    format!(
        "{{\"fit\":\"{}\",\"estimated_bytes\":{},\"budget_bytes\":{},\
         \"reasons\":{},\"qq_runnable\":{},\"qq_reasons\":{}}}",
        a.fit.as_str(),
        a.estimated_bytes,
        opt_u64(a.budget_bytes),
        str_array(&a.reasons),
        a.qq_runnable
            .map(|b| b.to_string())
            .unwrap_or_else(|| "null".into()),
        str_array(&a.qq_reasons)
    )
}

pub fn ram_json(ram: &RamInfo) -> String {
    format!(
        "{{\"total_bytes\":{},\"available_bytes\":{},\"budget_bytes\":{},\"source\":\"{}\"}}",
        opt_u64(ram.total_bytes),
        opt_u64(ram.available_bytes),
        opt_u64(ram.budget_bytes()),
        json_escape(&ram.source)
    )
}

pub fn models_json(models_dir: &Path, ram: &RamInfo) -> String {
    let models = list_models(models_dir, ram);
    let items: Vec<String> = models
        .iter()
        .map(|m| {
            format!(
                "{{\"name\":\"{}\",\"source\":\"{}\",\"file\":\"{}\",\"bytes\":{},\
                 \"manifest_bytes\":{},\"compressed\":{},\"license\":\"{}\",\
                 \"manifest_present\":{},\"file_present\":{},\"gguf\":{},\
                 \"gguf_error\":{},\"assessment\":{}}}",
                json_escape(&m.name),
                json_escape(&m.source),
                json_escape(&m.file),
                m.bytes,
                opt_u64(m.manifest_bytes),
                m.compressed,
                json_escape(&m.license),
                m.manifest_present,
                m.file_present,
                m.facts.as_ref().map(facts_json).unwrap_or_else(|| "null".into()),
                opt_str(&m.gguf_error),
                assessment_json(&m.assessment)
            )
        })
        .collect();
    format!(
        "{{\"models_dir\":\"{}\",\"models_dir_exists\":{},\"ram\":{},\
         \"models\":[{}],\"note\":\"header facts + fit estimate only; \
         selecting/running a model stays with qq (qq model select/generate)\"}}",
        json_escape(&models_dir.to_string_lossy()),
        models_dir.is_dir(),
        ram_json(ram),
        items.join(",")
    )
}

pub fn check_json(check: &PathCheck, ram: &RamInfo) -> String {
    format!(
        "{{\"path\":\"{}\",\"file_bytes\":{},\"ram\":{},\"gguf\":{},\"assessment\":{}}}",
        json_escape(&check.path.to_string_lossy()),
        check.file_bytes,
        ram_json(ram),
        facts_json(&check.facts),
        assessment_json(&check.assessment)
    )
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = crate::tests::test_tmp_root().join(format!(
            "qq-dash-models-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Minimal synthetic GGUF header (no weights), llama-shaped.
    fn synthetic_gguf(dim: u32, layers: u32, vocab: usize) -> Vec<u8> {
        fn s(out: &mut Vec<u8>, text: &str) {
            out.extend_from_slice(&(text.len() as u64).to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        }
        fn kv_str(out: &mut Vec<u8>, k: &str, v: &str) {
            s(out, k);
            out.extend_from_slice(&8u32.to_le_bytes());
            s(out, v);
        }
        fn kv_u32(out: &mut Vec<u8>, k: &str, v: u32) {
            s(out, k);
            out.extend_from_slice(&4u32.to_le_bytes());
            out.extend_from_slice(&v.to_le_bytes());
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"GGUF");
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&2u64.to_le_bytes()); // tensors
        out.extend_from_slice(&8u64.to_le_bytes()); // metadata
        kv_str(&mut out, "general.architecture", "llama");
        kv_str(&mut out, "general.name", "tiny-test");
        kv_u32(&mut out, "general.alignment", 32);
        kv_u32(&mut out, "llama.context_length", 4096);
        kv_u32(&mut out, "llama.embedding_length", dim);
        kv_u32(&mut out, "llama.block_count", layers);
        kv_u32(&mut out, "llama.attention.head_count", 4);
        s(&mut out, "tokenizer.ggml.tokens");
        out.extend_from_slice(&9u32.to_le_bytes()); // array
        out.extend_from_slice(&8u32.to_le_bytes()); // of strings
        out.extend_from_slice(&(vocab as u64).to_le_bytes());
        for i in 0..vocab {
            s(&mut out, &format!("tok{i}"));
        }
        for (name, dims, ty) in [
            ("token_embd.weight", vec![dim as u64, vocab as u64], 8u32), // Q8_0
            ("output.weight", vec![dim as u64, vocab as u64], 1u32),     // F16
        ] {
            s(&mut out, name);
            out.extend_from_slice(&(dims.len() as u32).to_le_bytes());
            for d in dims {
                out.extend_from_slice(&d.to_le_bytes());
            }
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&0u64.to_le_bytes());
        }
        out
    }

    #[test]
    fn gguf_header_facts_parsed_without_loading_vocab() {
        let dir = tmp_dir("facts");
        let path = dir.join("tiny.gguf");
        fs::write(&path, synthetic_gguf(64, 2, 128)).unwrap();
        let facts = inspect_gguf(&path).unwrap();
        assert_eq!(facts.version, 3);
        assert_eq!(facts.tensor_count, 2);
        assert_eq!(facts.architecture.as_deref(), Some("llama"));
        assert_eq!(facts.name.as_deref(), Some("tiny-test"));
        assert_eq!(facts.context_length, Some(4096));
        assert_eq!(facts.embedding_length, Some(64));
        assert_eq!(facts.block_count, Some(2));
        assert_eq!(facts.head_count, Some(4));
        assert_eq!(facts.vocab_size, Some(128));
        assert_eq!(facts.total_params, 2 * 64 * 128);
        assert!(facts.tensor_types.iter().any(|(t, n)| t == "Q8_0" && *n == 1));
        assert!(facts.data_offset >= facts.header_bytes);
        assert!(qq_refusal_reasons(&facts).is_empty());
    }

    #[test]
    fn gguf_rejects_garbage_truncation_and_absurd_counts() {
        let dir = tmp_dir("bad");
        let junk = dir.join("junk.gguf");
        fs::write(&junk, b"NOPE....").unwrap();
        assert!(inspect_gguf(&junk).unwrap_err().contains("bad magic"));
        let truncated = dir.join("trunc.gguf");
        fs::write(&truncated, &synthetic_gguf(64, 2, 128)[..40]).unwrap();
        assert!(inspect_gguf(&truncated).is_err());
        let mut evil = b"GGUF".to_vec();
        evil.extend_from_slice(&3u32.to_le_bytes());
        evil.extend_from_slice(&u64::MAX.to_le_bytes());
        evil.extend_from_slice(&u64::MAX.to_le_bytes());
        let evil_path = dir.join("evil.gguf");
        fs::write(&evil_path, evil).unwrap();
        assert!(inspect_gguf(&evil_path).unwrap_err().contains("absurd"));
    }

    #[test]
    fn fit_thresholds_ok_tight_toomuch_unknown() {
        let gib = 1024 * 1024 * 1024u64;
        let ram = RamInfo::from_override(4 * gib);
        // ~0.53 GiB estimate on 4 GiB: Ok.
        assert_eq!(assess(256 * 1024 * 1024, None, &ram).fit, Fit::Ok);
        // ~2.9 GiB estimate on 4 GiB (73%): Tight.
        assert_eq!(assess(2 * gib + gib / 8, None, &ram).fit, Fit::Tight);
        // ~5.25 GiB estimate on 4 GiB: TooMuch.
        assert_eq!(assess(4 * gib, None, &ram).fit, Fit::TooMuch);
        // No RAM known: no invented verdict.
        let unknown = assess(1024, None, &RamInfo::unknown());
        assert_eq!(unknown.fit, Fit::Unknown);
        assert!(unknown.reasons.iter().any(|r| r.contains("ram_bytes")));
        // Available RAM is the budget when known.
        let host = RamInfo {
            total_bytes: Some(16 * gib),
            available_bytes: Some(gib),
            source: "test".into(),
        };
        assert_eq!(assess(gib, None, &host).fit, Fit::TooMuch);
    }

    #[test]
    fn dequantized_estimate_can_make_quantized_model_toomuch() {
        // 100M params in a small stored file: qq dequantizes to
        // ~400 MB f32, which dominates the stored-size estimate.
        let dir = tmp_dir("dequant");
        let path = dir.join("big.gguf");
        fs::write(&path, synthetic_gguf(1024, 2, 50_000)).unwrap();
        let facts = inspect_gguf(&path).unwrap();
        assert_eq!(facts.total_params, 2 * 1024 * 50_000);
        let ram = RamInfo::from_override(384 * 1024 * 1024);
        let a = assess(1024, Some(&facts), &ram);
        assert_eq!(a.fit, Fit::TooMuch);
        assert!(a.reasons.iter().any(|r| r.contains("dequantized")));
        assert_eq!(a.qq_runnable, Some(false)); // params over qq cap
    }

    #[test]
    fn meminfo_parsing() {
        let (total, available) = parse_meminfo(
            "MemTotal:        4000000 kB\nMemFree: 100 kB\nMemAvailable:    2000000 kB\n",
        );
        assert_eq!(total, Some(4_000_000 * 1024));
        assert_eq!(available, Some(2_000_000 * 1024));
        assert_eq!(parse_meminfo("nothing here"), (None, None));
    }

    #[test]
    fn list_registry_manifest_loose_missing_and_traversal() {
        let dir = tmp_dir("list");
        let models = dir.join("qq.agent").join("models");
        // Registry entry with manifest (qq layout).
        let entry = models.join("tiny-test");
        fs::create_dir_all(&entry).unwrap();
        let gguf = synthetic_gguf(64, 2, 128);
        fs::write(entry.join("tiny.gguf"), &gguf).unwrap();
        fs::write(
            entry.join("model.txt"),
            format!(
                "name=tiny-test\nsource=local:/tmp/tiny.gguf\nfile=tiny.gguf\nbytes={}\ncompressed=false\nlicense=\n",
                gguf.len()
            ),
        )
        .unwrap();
        // Loose sideloaded file, no manifest.
        fs::write(models.join("loose.gguf"), &gguf).unwrap();
        // Compressed registry entry: listed, header honestly not read.
        let packed = models.join("packed");
        fs::create_dir_all(&packed).unwrap();
        fs::write(packed.join("packed.gguf.quChunk"), b"QQCK....").unwrap();
        fs::write(
            packed.join("model.txt"),
            "name=packed\nsource=local:x\nfile=packed.gguf.quChunk\nbytes=8\ncompressed=true\nlicense=mit\n",
        )
        .unwrap();
        // Manifest whose file is missing.
        let ghost = models.join("ghost");
        fs::create_dir_all(&ghost).unwrap();
        fs::write(
            ghost.join("model.txt"),
            "name=ghost\nsource=local:x\nfile=gone.gguf\nbytes=123\ncompressed=false\nlicense=\n",
        )
        .unwrap();
        // Crafted manifest trying to escape its entry dir.
        let evil = models.join("evil");
        fs::create_dir_all(&evil).unwrap();
        fs::write(
            evil.join("model.txt"),
            "name=evil\nsource=local:x\nfile=../../loose.gguf\nbytes=1\ncompressed=false\nlicense=\n",
        )
        .unwrap();

        let ram = RamInfo::from_override(4 * 1024 * 1024 * 1024);
        let listed = list_models(&models, &ram);
        let by_name = |n: &str| listed.iter().find(|m| m.name == n).unwrap();
        let tiny = by_name("tiny-test");
        assert!(tiny.manifest_present && tiny.file_present);
        assert_eq!(tiny.facts.as_ref().unwrap().architecture.as_deref(), Some("llama"));
        assert_eq!(tiny.assessment.fit, Fit::Ok);
        assert_eq!(tiny.assessment.qq_runnable, Some(true));
        let loose = by_name("loose");
        assert!(!loose.manifest_present);
        assert!(loose.source.contains("no manifest"));
        let packed = by_name("packed");
        assert!(packed.compressed && packed.facts.is_none());
        assert!(packed.gguf_error.as_deref().unwrap().contains("decompression"));
        let ghost = by_name("ghost");
        assert!(!ghost.file_present);
        assert_eq!(ghost.assessment.fit, Fit::Unknown);
        let evil = by_name("evil");
        assert!(!evil.file_present && evil.facts.is_none());
        assert!(evil.gguf_error.as_deref().unwrap().contains("rejected"));

        // Missing models dir: empty, not an error.
        assert!(list_models(&dir.join("nope"), &ram).is_empty());
        // Resolution prefers the qq layout when it exists.
        assert_eq!(resolve_models_dir(&dir, None), models);
        assert_eq!(
            resolve_models_dir(&dir.join("fresh"), None),
            dir.join("fresh").join("qq.agent").join("models")
        );
    }

    #[test]
    fn path_check_relative_absolute_and_refusals() {
        let dir = tmp_dir("check");
        fs::write(dir.join("tiny.gguf"), synthetic_gguf(64, 2, 128)).unwrap();
        let ram = RamInfo::from_override(4 * 1024 * 1024 * 1024);
        let rel = check_path(&dir, "tiny.gguf", &ram).unwrap();
        assert_eq!(rel.assessment.fit, Fit::Ok);
        let abs = check_path(&dir, dir.join("tiny.gguf").to_str().unwrap(), &ram).unwrap();
        assert_eq!(abs.facts.vocab_size, Some(128));
        assert_eq!(check_path(&dir, "missing.gguf", &ram).unwrap_err().0, 404);
        assert_eq!(check_path(&dir, "notes.txt", &ram).unwrap_err().0, 400);
        assert_eq!(check_path(&dir, "packed.gguf.quChunk", &ram).unwrap_err().0, 400);
        assert_eq!(check_path(&dir, "", &ram).unwrap_err().0, 400);
    }
}

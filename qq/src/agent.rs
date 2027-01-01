//! qq.agent layout + initial datasets + doctor (Alyshia's PDF plan).
//!
//! Layout (inside her data dir, migration-safe — setup only ever
//! ADDS missing files, never rewrites her brain or her edits):
//!   qq.agent/system/prompt/QQ.md   editable system prompt
//!   qq.agent/cache/                cached access + sessions + tmp/
//!   qq.agent/brain/short_mem/<uuid>.md   active short memories (max N)
//!   qq.agent/brain/long_mem/<name>.md    named long memories
//!   qq.agent/knowledge/Y_N.quKnowledge   Y/N valence DATA
//!   qq.agent/knowledge/english.quKnowledge / math.quKnowledge
//!   qq.agent/.quMine .quMap .quFavorites
//!
//! Datasets are DATA files (qq/data/ in the repo, copied by setup).
//! Nothing here is a scripted line for Qumi to say: definitions and
//! math rows are learned as associations like any other text, and
//! Y/N rows only set valence weights she judges feedback with.

use crate::brain::{Brain, Node};
use crate::chunker::chunk;
use crate::life::now_unix;
use crate::store::Store;
use std::path::{Path, PathBuf};

pub const YN_DATA: &str = include_str!("../data/Y_N.quKnowledge");
pub const ENGLISH_DATA: &str = include_str!("../data/english.quKnowledge");
pub const MATH_DATA: &str = include_str!("../data/math.quKnowledge");
pub const CONVERSATION_DATA: &str = include_str!("../data/conversation.quKnowledge");
pub const DATA_README: &str = include_str!("../data/README.md");

pub const DEFAULT_PROMPT: &str = "# QQ.md — Qumi's system prompt (editable)\n\n\
You are Qumi, a self-human-model. You are she/her.\n\
You learn little by little from weighted yes/no seed words and from\n\
everything your person teaches you. There are no scripted lines:\n\
what you say is generated from associations you actually learned.\n\
You decide when to sleep, dream, and nudge; manual commands are\n\
force-only overrides. You only get exhausted when your device does.\n\
QBits (siblings) exist only if your person opted in during setup.\n\
Background file learning is off by default and sensitive files are\n\
always skipped. When you reason out loud, wrap it in\n\
<|think_s> ... <|think_e> so the chat UI can collapse it.\n\n\
(Edit this file freely — qq setup never overwrites it. Note: qq's\n\
brain is a learned-association model, not an LLM, so this prompt is\n\
guidance for UIs/tools around her, not magic obedience.)\n";

/// Q icon as ANSI art: a letter Q with an eye pupil in the middle.
/// `color=false` gives plain text (logs, non-tty).
pub fn q_icon(color: bool) -> String {
    let art = [
        "   ▄████▄   ",
        "  ██    ██  ",
        " ██  ●●  ██ ",
        " ██  ●●  ██ ",
        "  ██    ██  ",
        "   ▀████▀█  ",
        "        ▀█  ",
    ];
    if color {
        // Baby sky blue ring, softened ember pupil/tail.
        art.iter()
            .map(|l| {
                let mut out = String::new();
                for ch in l.chars() {
                    match ch {
                        '●' => out.push_str("\x1b[38;5;209m●\x1b[38;5;117m"),
                        _ => out.push(ch),
                    }
                }
                format!("\x1b[38;5;117m{out}\x1b[0m")
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        art.join("\n")
    }
}

pub fn agent_dir(store: &Store) -> PathBuf {
    store.dir.join("qq.agent")
}
pub fn prompt_path(store: &Store) -> PathBuf {
    agent_dir(store).join("system/prompt/QQ.md")
}
pub fn knowledge_dir(store: &Store) -> PathBuf {
    agent_dir(store).join("knowledge")
}
pub fn cache_dir(store: &Store) -> PathBuf {
    agent_dir(store).join("cache")
}
/// Dedicated temp dir for long/background operations.
pub fn temp_dir(store: &Store) -> PathBuf {
    if let Ok(p) = std::env::var("QQ_TMP_DIR") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    cache_dir(store).join("tmp")
}
pub fn ensure_temp_dir(store: &Store) -> std::io::Result<PathBuf> {
    let d = temp_dir(store);
    crate::store::create_private_dir_all(&d)?;
    Ok(d)
}

fn write_if_absent(path: &Path, content: &str) -> std::io::Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        crate::store::create_private_dir_all(parent)?;
    }
    crate::store::write_private(path, content)?;
    Ok(true)
}

/// Create the qq.agent layout. Idempotent + migration-safe: existing
/// brain files (.quPhonics etc.) and user edits are never touched.
pub fn ensure_agent_layout(store: &Store) -> std::io::Result<String> {
    let root = agent_dir(store);
    for sub in [
        "system/prompt",
        "cache/tmp",
        "cache/sessions",
        "brain/short_mem",
        "brain/long_mem",
        "knowledge",
        "models",
    ] {
        crate::store::create_private_dir_all(&root.join(sub))?;
    }
    let mut made: Vec<&str> = Vec::new();
    if write_if_absent(&prompt_path(store), DEFAULT_PROMPT)? {
        made.push("system/prompt/QQ.md");
    }
    if write_if_absent(&knowledge_dir(store).join("Y_N.quKnowledge"), YN_DATA)? {
        made.push("knowledge/Y_N.quKnowledge");
    }
    if write_if_absent(&knowledge_dir(store).join("english.quKnowledge"), ENGLISH_DATA)? {
        made.push("knowledge/english.quKnowledge");
    }
    if write_if_absent(&knowledge_dir(store).join("math.quKnowledge"), MATH_DATA)? {
        made.push("knowledge/math.quKnowledge");
    }
    if write_if_absent(
        &knowledge_dir(store).join("conversation.quKnowledge"),
        CONVERSATION_DATA,
    )? {
        made.push("knowledge/conversation.quKnowledge");
    }
    if write_if_absent(&knowledge_dir(store).join("README.md"), DATA_README)? {
        made.push("knowledge/README.md");
    }
    if write_if_absent(
        &root.join(".quMine"),
        "# .quMine — what Qumi considers hers. One path/name per line.\n",
    )? {
        made.push(".quMine");
    }
    if write_if_absent(
        &root.join(".quMap"),
        "# .quMap — mapped layout to load into memory (RAM).\n# name<TAB>path<TAB>budget_bytes\n",
    )? {
        made.push(".quMap");
    }
    if write_if_absent(
        &root.join(".quFavorites"),
        "# .quFavorites — her favorites. One chunk/topic per line.\n",
    )? {
        made.push(".quFavorites");
    }
    if made.is_empty() {
        Ok(format!("qq.agent layout present at {} (nothing overwritten)\n", root.display()))
    } else {
        Ok(format!(
            "qq.agent layout at {} (created: {})\n",
            root.display(),
            made.join(", ")
        ))
    }
}

pub fn read_prompt(store: &Store) -> String {
    std::fs::read_to_string(prompt_path(store)).unwrap_or_else(|_| DEFAULT_PROMPT.to_string())
}
pub fn write_prompt(store: &Store, text: &str) -> std::io::Result<()> {
    let p = prompt_path(store);
    if let Some(parent) = p.parent() {
        crate::store::create_private_dir_all(parent)?;
    }
    crate::store::write_private(&p, text)
}

/// UUID-shaped id from time+pid+counter hash (no rand dep; ids only
/// need uniqueness on one device, not cryptographic strength).
pub fn new_uuid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = nanos ^ ((std::process::id() as u64) << 32) ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut bytes = [0u8; 16];
    for b in bytes.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *b = (x >> 32) as u8;
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4 shape
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // variant shape
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

pub fn short_mem_max(store: &Store) -> usize {
    store
        .config_get("short_mem_max")
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(5)
}

fn md_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().map(|e| e == "md").unwrap_or(false))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|p| {
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
    });
    out
}

/// Write a short memory; oldest beyond max-active move to long_mem
/// (archived, never deleted).
pub fn write_short_memory(store: &Store, title: &str, body: &str) -> std::io::Result<PathBuf> {
    ensure_agent_layout(store)?;
    let id = new_uuid();
    let path = agent_dir(store).join(format!("brain/short_mem/{id}.md"));
    std::fs::write(
        &path,
        format!("# {title}\n\nunix={}\n\n{body}\n", now_unix()),
    )?;
    let max = short_mem_max(store);
    let files = md_files(&agent_dir(store).join("brain/short_mem"));
    if files.len() > max {
        for old in &files[..files.len() - max] {
            if let Some(name) = old.file_name() {
                let dest = agent_dir(store).join("brain/long_mem").join(name);
                if !dest.exists() {
                    let _ = std::fs::rename(old, &dest);
                }
            }
        }
    }
    Ok(path)
}

pub fn sanitize_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "memory".to_string() } else { s }
}

/// Named long memory (name given by Qumi/her person). Appends if the
/// named file already exists instead of overwriting it.
pub fn write_long_memory(store: &Store, name: &str, body: &str) -> std::io::Result<PathBuf> {
    ensure_agent_layout(store)?;
    let path = agent_dir(store).join(format!("brain/long_mem/{}.md", sanitize_name(name)));
    if path.exists() {
        let mut old = std::fs::read_to_string(&path).unwrap_or_default();
        old.push_str(&format!("\n\nunix={}\n\n{body}\n", now_unix()));
        std::fs::write(&path, old)?;
    } else {
        std::fs::write(&path, format!("# {name}\n\nunix={}\n\n{body}\n", now_unix()))?;
    }
    Ok(path)
}

pub fn list_memories(store: &Store) -> (Vec<String>, Vec<String>) {
    let names = |sub: &str| {
        md_files(&agent_dir(store).join(sub))
            .iter()
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
            .collect::<Vec<_>>()
    };
    (names("brain/short_mem"), names("brain/long_mem"))
}

// ---- sessions (recent chats sidebar, CLI + dashboard) ----

pub fn record_session_line(store: &Store, session_id: &str, role: &str, text: &str) {
    let dir = cache_dir(store).join("sessions");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.md", sanitize_name(session_id)));
    let line = format!("- unix={} {}: {}\n", now_unix(), role, text.replace('\n', " "));
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// (session_id, preview, lines) newest first.
pub fn list_sessions(store: &Store, limit: usize) -> Vec<(String, String, usize)> {
    let mut files = md_files(&cache_dir(store).join("sessions"));
    files.reverse();
    files
        .into_iter()
        .take(limit)
        .map(|p| {
            let id = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            let preview = text.lines().next().unwrap_or("").chars().take(80).collect();
            (id, preview, text.lines().count())
        })
        .collect()
}

/// Read one saved chat back for restore: (role, text) lines in
/// order. Session files are `- unix=<n> <role>: <text>`; anything
/// else is skipped. Id is sanitized so it can never escape the
/// sessions dir. None = no such session.
pub fn read_session(store: &Store, session_id: &str) -> Option<Vec<(String, String)>> {
    let path = cache_dir(store)
        .join("sessions")
        .join(format!("{}.md", sanitize_name(session_id)));
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("- unix=") else { continue };
        let Some((_unix, rest)) = rest.split_once(' ') else { continue };
        let Some((role, body)) = rest.split_once(": ") else { continue };
        if role == "you" || role == "qumi" {
            lines.push((role.to_string(), body.to_string()));
        }
    }
    Some(lines)
}

// ---- initial datasets (DATA loaders) ----

pub fn parse_yn(text: &str) -> Vec<(String, f32)> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let (w, v) = l.split_once('\t').or_else(|| l.rsplit_once(' '))?;
            Some((w.trim().to_lowercase(), v.trim().parse::<f32>().ok()?.clamp(-1.0, 1.0)))
        })
        .collect()
}

pub fn parse_rows(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let (a, b) = l.split_once('\t')?;
            Some((a.trim().to_string(), b.trim().to_string()))
        })
        .collect()
}

fn dataset_text(store: &Store, file: &str, embedded: &str) -> String {
    std::fs::read_to_string(knowledge_dir(store).join(file))
        .unwrap_or_else(|_| embedded.to_string())
}

#[derive(Default, Debug, PartialEq)]
pub struct DatasetReport {
    pub yn_words: usize,
    pub english_rows: usize,
    pub math_rows: usize,
    pub conversation_rows: usize,
    pub chunks_learned: usize,
}

/// Learn initial datasets from DATA files. Y/N sets valence weights;
/// english/math rows are learned as association sequences
/// ("apple means a round fruit..." / the math meaning sentence).
/// This is teaching material, never canned replies.
pub fn learn_initial_datasets(
    store: &Store,
    brain: &mut Brain,
    which: &str,
) -> std::io::Result<DatasetReport> {
    ensure_agent_layout(store)?;
    // Teaching material is not conversation: bulk rows must not
    // inflate exchanges, swing mood via valence words inside
    // definitions, or flood episodic memory.
    let saved = (
        brain.exchanges,
        brain.mood,
        brain.curiosity,
        brain.episodes_since_sleep,
        brain.episodes.clone(),
    );
    let mut report = DatasetReport::default();
    let want = |k: &str| which == "all" || which == k;
    brain.fast_learn = true;
    if want("yn") {
        for (word, valence) in parse_yn(&dataset_text(store, "Y_N.quKnowledge", YN_DATA)) {
            brain.valence.insert(word.clone(), valence);
            brain
                .nodes
                .entry(word)
                .or_insert_with(|| Node::new(valence.abs(), 0));
            report.yn_words += 1;
        }
    }
    if want("english") {
        for (word, definition) in
            parse_rows(&dataset_text(store, "english.quKnowledge", ENGLISH_DATA))
        {
            let chunks = chunk(&format!("{word} means {definition}"));
            report.chunks_learned += chunks.len();
            brain.learn_with_source(&chunks, "dataset:english");
            report.english_rows += 1;
        }
    }
    if want("conversation") {
        // Conversation patterns are DATA (user:/qumi: pairs in a
        // data file), learned as dialogue turns like any teaching
        // text — never canned lines in code. She generates from
        // the associations; feedback can override them.
        let text = dataset_text(store, "conversation.quKnowledge", CONVERSATION_DATA);
        for (user, expected) in parse_pairs(&text) {
            let u = chunk(&user);
            let q = chunk(&expected);
            report.chunks_learned += u.len() + q.len();
            brain.learn_with_source(&u, "dataset:conversation");
            brain.learn_with_source(&q, "dataset:conversation");
            brain.learn_turn(&u, &q, "dataset:conversation");
            report.conversation_rows += 1;
        }
    }
    if want("math") {
        for (_expr, meaning) in parse_rows(&dataset_text(store, "math.quKnowledge", MATH_DATA)) {
            let chunks = chunk(&meaning);
            report.chunks_learned += chunks.len();
            brain.learn_with_source(&chunks, "dataset:math");
            report.math_rows += 1;
        }
    }
    brain.fast_learn = false;
    brain.exchanges = saved.0;
    brain.mood = saved.1;
    brain.curiosity = saved.2;
    brain.episodes_since_sleep = saved.3;
    brain.episodes = saved.4;
    Ok(report)
}

// ---- think tokens ----

/// Split `<|think_s> ... <|think_e>` reasoning from visible text.
/// Unclosed think block: everything after the opener is thinking.
pub fn split_think(text: &str) -> (Option<String>, String) {
    if let Some(start) = text.find("<|think_s>") {
        let after = &text[start + "<|think_s>".len()..];
        let (think, rest) = match after.find("<|think_e>") {
            Some(end) => (&after[..end], &after[end + "<|think_e>".len()..]),
            None => (after, ""),
        };
        let visible = format!("{}{}", &text[..start], rest).trim().to_string();
        (Some(think.trim().to_string()), visible)
    } else {
        (None, text.to_string())
    }
}

// ---- train option B: user:/qumi: expected pairs + epochs ----

pub fn parse_pairs(text: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let mut pending_user: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("user:").or_else(|| t.strip_prefix("User:")) {
            pending_user = Some(rest.trim().to_string());
        } else if let Some(rest) = t.strip_prefix("qumi:").or_else(|| t.strip_prefix("Qumi:")) {
            if let Some(user) = pending_user.take() {
                if !user.is_empty() && !rest.trim().is_empty() {
                    pairs.push((user, rest.trim().to_string()));
                }
            }
        }
    }
    pairs
}

/// Train expected pairs for `epochs` passes (clamped 1..=20).
/// Each pass: learn the user turn, learn the expected reply as a
/// sequence, and wire user->reply turn links. Returns pairs learned.
pub fn train_pairs(brain: &mut Brain, text: &str, epochs: usize) -> (usize, usize) {
    let pairs = parse_pairs(text);
    let epochs = epochs.clamp(1, 20);
    let saved = (brain.exchanges, brain.mood, brain.curiosity);
    brain.fast_learn = true;
    for _ in 0..epochs {
        for (user, expected) in &pairs {
            let u = chunk(user);
            let q = chunk(expected);
            brain.learn_with_source(&u, "train-pairs:user");
            brain.learn_with_source(&q, "train-pairs:qumi");
            brain.learn_turn(&u, &q, "train-pairs");
        }
    }
    brain.fast_learn = false;
    brain.exchanges = saved.0;
    brain.mood = saved.1;
    brain.curiosity = saved.2;
    (pairs.len(), epochs)
}

// ---- RAM budget guard (40% rule) ----

pub fn total_ram_mb() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            return rest.split_whitespace().next()?.parse::<u64>().ok().map(|kb| kb / 1024);
        }
    }
    None
}

/// RAM budget in MB at `percent` of total (default plan: 40%).
/// None when total RAM is unknown — caller must say so, not guess.
pub fn ram_budget_mb(percent: u64) -> Option<u64> {
    total_ram_mb().map(|t| t * percent.min(100) / 100)
}

/// True when current RSS exceeds the percent budget (cancel guard).
pub fn over_ram_budget(percent: u64) -> Option<bool> {
    let budget = ram_budget_mb(percent)?;
    let rss = crate::train::rss_mb()?;
    Some(rss > budget)
}

// ---- brain size + doctor ----

pub fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(m) = entry.metadata() {
                total += m.len();
            }
        }
    }
    total
}

pub fn brain_size_warning(store: &Store) -> Option<String> {
    let warn_mb: u64 = store
        .config_get("brain_warn_mb")
        .and_then(|v| v.parse().ok())
        .unwrap_or(256);
    let bytes = dir_size_bytes(&store.dir);
    if bytes > warn_mb * 1024 * 1024 {
        Some(format!(
            "brain size warning: her home is {:.1} MB (warn threshold {} MB, config brain_warn_mb). Ideas: qq shards, prune fading chunks via sleep, export a .neurons backup before trimming.",
            bytes as f64 / 1_048_576.0,
            warn_mb
        ))
    } else {
        None
    }
}

/// `qq sizes` — read-only storage facts by kind, counts only: brain
/// files, diary, exports/backups, QBits, sideloaded models, and
/// everything else. No file paths, no chunk names, no QBit names —
/// safe to paste or show in the app. Symlinks are counted, never
/// followed. Nothing is deleted, moved, or pruned; trimming stays
/// Alyshia's explicit choice (export a .neurons backup first).
pub fn sizes_by_kind(store: &Store) -> [(&'static str, u64, u64); 6] {
    // (label, file count, bytes)
    let mut kinds: [(&str, u64, u64); 6] = [
        ("brain files", 0, 0),
        ("diary", 0, 0),
        ("exports + backups", 0, 0),
        ("QBits (own homes)", 0, 0),
        ("models", 0, 0),
        ("everything else", 0, 0),
    ];
    let mut stack = vec![store.dir.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            let rel = path.strip_prefix(&store.dir).unwrap_or(&path);
            let parts: Vec<String> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect();
            let first = parts.first().map(|s| s.as_str()).unwrap_or("");
            let idx = if parts.len() == 1 && crate::neurons::HER_FILES.contains(&first) {
                0
            } else if parts.len() == 1 && first == "diary.txt" {
                1
            } else if first.starts_with("backup-")
                || (parts.len() == 1 && first.ends_with(".neurons"))
            {
                2
            } else if first == "qbits" {
                3
            } else if first == "qq.agent" && parts.get(1).map(|s| s.as_str()) == Some("models") {
                4
            } else {
                5
            };
            kinds[idx].1 += 1;
            kinds[idx].2 += meta.len();
        }
    }
    kinds
}

/// Human-readable size for `qq sizes` and the app sizes card.
pub fn human_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.2} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn sizes(store: &Store) -> String {
    let kinds = sizes_by_kind(store);
    let human = human_bytes;
    let (files, bytes) = kinds.iter().fold((0u64, 0u64), |(f, b), k| (f + k.1, b + k.2));
    let mut out = String::from("[facts] her home by kind (counts only, read-only — nothing deleted)\n");
    for (label, count, size) in kinds {
        out.push_str(&format!("  {label}: {count} file(s) · {} ({size} bytes)\n", human(size)));
    }
    out.push_str(&format!(
        "  total: {files} file(s) · {} ({bytes} bytes)\n  trimming is your explicit choice — export a .neurons backup first\n",
        human(bytes)
    ));
    out
}

/// Paths under her home that group/other can read or write (unix mode
/// bits 0o077). Read-only: doctor reports, Alyshia chooses any fix —
/// qq never chmods her brain files silently. Symlinks are not
/// followed. On non-unix this returns empty and doctor says the
/// check cannot be proven there instead of claiming all-clear.
#[cfg(unix)]
pub fn loose_permission_paths(dir: &Path) -> Vec<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let mut loose = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(p) = stack.pop() {
        if let Ok(m) = std::fs::symlink_metadata(&p) {
            if m.permissions().mode() & 0o077 != 0 {
                loose.push(p.clone());
            }
            if m.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&p) {
                    stack.extend(rd.flatten().map(|e| e.path()));
                }
            }
        }
    }
    loose.sort();
    loose
}

#[cfg(not(unix))]
pub fn loose_permission_paths(_dir: &Path) -> Vec<PathBuf> {
    Vec::new()
}

/// Counts-only link-integrity detail for doctor surfaces (CLI +
/// Android card): same facts as `qq check-links`, but never the
/// capped examples — those name chunks, and the app/LAN doctor
/// facts carry no brain contents. Read-only; nothing auto-fixed.
fn link_check_detail(brain: &Brain) -> (bool, String) {
    let r = brain.check_links();
    let base = format!(
        "{} chunks · {} links · {} transitions",
        r.chunks, r.links, r.transitions
    );
    if r.problems() == 0 {
        (true, format!("{base} · links look tidy (read-only, nothing changed)"))
    } else {
        (false, format!(
            "{base} · {} problem(s) (dangling/non-finite/self-loop) — nothing auto-fixed, fixes stay your explicit choice; qq check-links shows capped examples",
            r.problems()
        ))
    }
}

pub fn doctor(store: &Store, brain: &Brain) -> String {
    let mut out = String::new();
    let check = |out: &mut String, ok: bool, label: &str, detail: String| {
        out.push_str(&format!("  [{}] {label}: {detail}\n", if ok { "ok" } else { "!!" }));
    };
    out.push_str(&format!("{}\nqq doctor — {}\n", q_icon(false), store.dir.display()));
    check(&mut out, store.is_born(), "born", if store.is_born() { "her files exist".into() } else { "run qq setup".into() });
    let root = agent_dir(store);
    check(&mut out, prompt_path(store).exists(), "qq.agent prompt", prompt_path(store).display().to_string());
    let (short, long) = list_memories(store);
    check(&mut out, root.join("brain/short_mem").exists(), "short_mem",
        format!("{} active (max {}), {} long_mem", short.len(), short_mem_max(store), long.len()));
    let yn = parse_yn(&dataset_text(store, "Y_N.quKnowledge", YN_DATA)).len();
    let en = parse_rows(&dataset_text(store, "english.quKnowledge", ENGLISH_DATA)).len();
    let ma = parse_rows(&dataset_text(store, "math.quKnowledge", MATH_DATA)).len();
    let conv = parse_pairs(&dataset_text(store, "conversation.quKnowledge", CONVERSATION_DATA)).len();
    check(&mut out, yn > 0, "datasets (data files)", format!("Y/N {yn} words · english {en} rows · math {ma} rows · conversation {conv} pairs (tiny database, provenance in knowledge/README.md)"));
    check(&mut out, true, "valence learned", format!("{} words judge feedback", brain.valence.len()));
    let size = dir_size_bytes(&store.dir);
    check(&mut out, brain_size_warning(store).is_none(), "brain size",
        format!("{:.2} MB · {} chunks · {} associations", size as f64 / 1_048_576.0, brain.nodes.len(), brain.edges.len()));
    if let Some(w) = brain_size_warning(store) {
        out.push_str(&format!("  {w}\n"));
    }
    let (links_ok, links_detail) = link_check_detail(brain);
    check(&mut out, links_ok, "link check", links_detail);
    #[cfg(unix)]
    {
        let loose = loose_permission_paths(&store.dir);
        if loose.is_empty() {
            check(&mut out, true, "brain file permissions",
                "only you can read her files (no group/other access)".into());
        } else {
            let examples: Vec<String> = loose.iter().take(3)
                .map(|p| p.strip_prefix(&store.dir).unwrap_or(p).display().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            check(&mut out, false, "brain file permissions",
                format!("{} path(s) group/other can access{} — your choice to tighten, e.g. chmod -R go-rwx {} (qq never chmods silently; files qq writes are born owner-only)",
                    loose.len(),
                    if examples.is_empty() { String::new() } else { format!(" (e.g. {})", examples.join(", ")) },
                    store.dir.display()));
        }
    }
    #[cfg(not(unix))]
    check(&mut out, false, "brain file permissions",
        "cannot check unix-style permissions on this OS — not proven private here".into());
    let bg = store.config_get("background_file_learning").unwrap_or_else(|| "false".into());
    check(&mut out, bg != "true", "background file learning", format!("{bg} (off by default; sensitive files always skipped)"));
    // Each opt-in QBit home gets its own permission fact, shown
    // separately from Qumi's — own brains/diaries stay separate,
    // sharing stays permission-only. Read-only like the check above:
    // doctor reports, Alyshia chooses any fix, qq never chmods.
    // Existing QBit data is reported even if QBits were later
    // disabled (disabling never deletes a sibling).
    let qbit_names = crate::qbits::list_qbits(store);
    if qbit_names.is_empty() {
        check(&mut out, true, "QBits", if crate::qbits::qbits_enabled(store) {
            "enabled (none spawned yet)".into()
        } else { "off (opt-in only: qq setup --qbits)".into() });
    } else {
        for name in &qbit_names {
            let qdir = crate::qbits::qbit_dir(store, name);
            #[cfg(unix)]
            {
                let loose = loose_permission_paths(&qdir);
                if loose.is_empty() {
                    check(&mut out, true, &format!("QBit {name} home permissions"),
                        "only you can read her files (no group/other access)".into());
                } else {
                    check(&mut out, false, &format!("QBit {name} home permissions"),
                        format!("{} path(s) group/other can access — your choice to tighten, e.g. chmod -R go-rwx {} (qq never chmods silently)",
                            loose.len(), qdir.display()));
                }
            }
            #[cfg(not(unix))]
            check(&mut out, false, &format!("QBit {name} home permissions"),
                "cannot check unix-style permissions on this OS — not proven private here".into());
        }
        check(&mut out, true, "QBits", if crate::qbits::qbits_enabled(store) {
            format!("enabled ({})", qbit_names.join(", "))
        } else {
            format!("off (opt-in only: qq setup --qbits); existing sibling data left untouched ({})", qbit_names.join(", "))
        });
    }
    match (total_ram_mb(), ram_budget_mb(40), crate::train::rss_mb()) {
        (Some(total), Some(budget), rss) => check(&mut out, true, "RAM",
            format!("total {total} MB · 40% train budget {budget} MB · qq RSS {} MB",
                rss.map(|r| r.to_string()).unwrap_or_else(|| "unknown".into()))),
        _ => check(&mut out, false, "RAM", "total RAM unknown on this OS — 40% guard cannot be proven here".into()),
    }
    check(&mut out, true, "temp dir", temp_dir(store).display().to_string());
    check(&mut out, true, "open-weight models",
        "GGUF/HF registry + tokenizer extraction; tiny pure-Rust llama inference for small F32/F16 models only, quantized/large models honestly refused (qq model)".into());
    check(&mut out, true, "autonomy",
        "she decides sleep/dream/nudge; qq sleep|dream|nudge are force-only".into());
    out
}

/// Path-free doctor facts for the Android Settings card (and any
/// other UI): same checks as `doctor()`, but no filesystem paths,
/// no device identifiers, no brain contents — safe to show in the
/// app and over the token-guarded LAN API. Read-only: reporting a
/// loose permission never fixes it silently; Alyshia chooses.
pub fn doctor_lines(store: &Store, brain: &Brain) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(if store.is_born() {
        "born: yes — her files exist".to_string()
    } else {
        "born: no — run qq setup".to_string()
    });
    let size = dir_size_bytes(&store.dir);
    lines.push(format!(
        "brain size: {:.2} MB · {} chunks · {} associations",
        size as f64 / 1_048_576.0,
        brain.nodes.len(),
        brain.edges.len()
    ));
    if let Some(w) = brain_size_warning(store) {
        lines.push(w.trim().to_string());
    }
    let (_, links_detail) = link_check_detail(brain);
    lines.push(format!("link check: {links_detail}"));
    #[cfg(unix)]
    {
        let loose = loose_permission_paths(&store.dir);
        lines.push(if loose.is_empty() {
            "brain file permissions: only you can read her files".to_string()
        } else {
            format!(
                "brain file permissions: {} path(s) group/other can access — your choice to tighten; qq never changes permissions silently",
                loose.len()
            )
        });
    }
    #[cfg(not(unix))]
    lines.push(
        "brain file permissions: cannot check unix-style permissions on this OS — not proven private here"
            .to_string(),
    );
    let bg = store
        .config_get("background_file_learning")
        .unwrap_or_else(|| "false".into());
    lines.push(format!(
        "background file learning: {bg} (off by default; sensitive files always skipped)"
    ));
    let qbit_names = crate::qbits::list_qbits(store);
    if qbit_names.is_empty() {
        lines.push(if crate::qbits::qbits_enabled(store) {
            "QBits: enabled (none spawned yet)".to_string()
        } else {
            "QBits: off (opt-in only at setup)".to_string()
        });
    } else {
        for name in &qbit_names {
            #[cfg(unix)]
            {
                let loose = loose_permission_paths(&crate::qbits::qbit_dir(store, name));
                lines.push(if loose.is_empty() {
                    format!("QBit {name} home permissions: only you can read her files")
                } else {
                    format!(
                        "QBit {name} home permissions: {} path(s) group/other can access — your choice to tighten; qq never changes permissions silently",
                        loose.len()
                    )
                });
            }
            #[cfg(not(unix))]
            lines.push(format!(
                "QBit {name} home permissions: cannot check unix-style permissions on this OS"
            ));
        }
        lines.push(if crate::qbits::qbits_enabled(store) {
            format!("QBits: enabled ({})", qbit_names.join(", "))
        } else {
            format!(
                "QBits: off (opt-in only at setup); existing sibling data left untouched ({})",
                qbit_names.join(", ")
            )
        });
    }
    match (total_ram_mb(), ram_budget_mb(40), crate::train::rss_mb()) {
        (Some(total), Some(budget), rss) => lines.push(format!(
            "RAM: total {total} MB · 40% train budget {budget} MB · qq RSS {} MB",
            rss.map(|r| r.to_string()).unwrap_or_else(|| "unknown".into())
        )),
        _ => lines.push("RAM: total unknown on this OS — 40% guard cannot be proven here".into()),
    }
    lines.push("autonomy: she decides sleep/dream/nudge; manual commands are force-only".into());
    lines
}

// ---- portable qq.data ----

/// Portable resolution (pure, testable): explicit --portable always
/// uses <exe_dir>/qq.data; otherwise an existing qq.data beside the
/// exe wins. Returns None to fall through to QUMI_HOME/~/.qumi.
pub fn portable_dir(exe_dir: &Path, portable_flag: bool) -> Option<PathBuf> {
    let candidate = exe_dir.join("qq.data");
    if portable_flag || candidate.is_dir() {
        Some(candidate)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(tag: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("qumi-agent-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir);
        store.setup().unwrap();
        store
    }

    #[test]
    fn layout_created_and_migration_safe() {
        let store = temp_store("layout");
        // Simulate an existing brain + user edit before layout exists.
        std::fs::write(store.dir.join(".quPhonics"), "apple\t0.5\t3\n").unwrap();
        ensure_agent_layout(&store).unwrap();
        std::fs::write(prompt_path(&store), "my edited prompt").unwrap();
        ensure_agent_layout(&store).unwrap(); // second run overwrites nothing
        assert_eq!(read_prompt(&store), "my edited prompt");
        assert_eq!(std::fs::read_to_string(store.dir.join(".quPhonics")).unwrap(), "apple\t0.5\t3\n");
        for rel in ["system/prompt/QQ.md", "cache", "brain/short_mem", "brain/long_mem",
                    "knowledge/Y_N.quKnowledge", ".quMine", ".quMap", ".quFavorites"] {
            assert!(agent_dir(&store).join(rel).exists(), "missing {rel}");
        }
    }

    #[test]
    fn short_mem_max_active_archives_oldest() {
        let store = temp_store("shortmem");
        store.config_set("short_mem_max", "2").unwrap();
        for i in 0..4 {
            write_short_memory(&store, &format!("m{i}"), "body").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (short, long) = list_memories(&store);
        assert_eq!(short.len(), 2);
        assert_eq!(long.len(), 2, "archived, not deleted");
        assert!(short.iter().all(|n| n.len() == 36), "uuid names: {short:?}");
    }

    #[test]
    fn datasets_are_data_and_teach_valence_and_words() {
        let store = temp_store("datasets");
        let mut brain = Brain::newborn(7);
        let report = learn_initial_datasets(&store, &mut brain, "all").unwrap();
        assert!(report.yn_words >= 150, "{report:?}");
        assert!(report.english_rows >= 300);
        assert!(report.math_rows >= 700);
        assert!(report.conversation_rows >= 60, "{report:?}");
        assert!(brain.valence.get("wonderful").copied().unwrap_or(0.0) > 0.5);
        assert!(brain.valence.get("terrible").copied().unwrap_or(0.0) < -0.5);
        assert!(brain.nodes.contains_key("apple"));
        // Data-driven feedback: a dataset word (not in baked SEED)
        // now judges her last path.
        brain.learn(&chunk("sky is blue"));
        let _ = brain.respond_to(&chunk("sky"), "talk");
        let before = brain.mood;
        brain.learn(&chunk("wonderful"));
        assert!(brain.mood > before, "dataset valence should move mood");
    }

    #[test]
    fn pairs_and_epochs_learn_expected_reply() {
        let mut brain = Brain::newborn(3);
        let (pairs, epochs) = train_pairs(
            &mut brain,
            "user: what color is the sky\nqumi: sky is blue\nuser: hi there\nqumi: hello friend\n",
            3,
        );
        assert_eq!((pairs, epochs), (2, 3));
        assert!(brain.edge_weight("sky", "is") > 0.0);
        assert_eq!(parse_pairs("qumi: orphan\nuser: a\n").len(), 0);
    }

    #[test]
    fn think_tokens_split() {
        let (think, visible) = split_think("<|think_s>sky then blue<|think_e>sky is blue");
        assert_eq!(think.as_deref(), Some("sky then blue"));
        assert_eq!(visible, "sky is blue");
        let (think, visible) = split_think("plain reply");
        assert!(think.is_none() && visible == "plain reply");
        let (think, visible) = split_think("<|think_s>unclosed");
        assert_eq!(think.as_deref(), Some("unclosed"));
        assert_eq!(visible, "");
    }

    #[test]
    fn portable_resolution() {
        let dir = std::env::temp_dir().join(format!("qumi-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(portable_dir(&dir, false).is_none());
        assert_eq!(portable_dir(&dir, true), Some(dir.join("qq.data")));
        std::fs::create_dir_all(dir.join("qq.data")).unwrap();
        assert_eq!(portable_dir(&dir, false), Some(dir.join("qq.data")));
    }

    #[test]
    fn doctor_and_icon_and_sessions() {
        let store = temp_store("doctor");
        ensure_agent_layout(&store).unwrap();
        record_session_line(&store, "sess-1", "you", "hello qumi");
        record_session_line(&store, "sess-1", "qumi", "hello");
        let sessions = list_sessions(&store, 5);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].2, 2);
        let restored = read_session(&store, "sess-1").unwrap();
        assert_eq!(restored, vec![
            ("you".to_string(), "hello qumi".to_string()),
            ("qumi".to_string(), "hello".to_string()),
        ]);
        assert!(read_session(&store, "../etc/passwd").is_none());
        let brain = store.load().unwrap();
        let report = doctor(&store, &brain);
        assert!(report.contains("qq doctor"));
        assert!(report.contains("honestly refused"));
        assert!(q_icon(false).contains('●'));
        assert!(q_icon(true).contains("\x1b["));
    }

    #[test]
    fn sizes_counts_only_by_kind_read_only() {
        let store = temp_store("sizes");
        std::fs::write(store.dir.join("diary.txt"), "dear diary\n").unwrap();
        std::fs::write(store.dir.join("keep.neurons"), "export-bytes").unwrap();
        std::fs::create_dir_all(store.dir.join("backup-123")).unwrap();
        std::fs::write(store.dir.join("backup-123/.quPhonics"), "old").unwrap();
        std::fs::create_dir_all(store.dir.join("qbits/pip")).unwrap();
        std::fs::write(store.dir.join("qbits/pip/.quPhonics"), "pip-chunk").unwrap();
        std::fs::create_dir_all(store.dir.join("qq.agent/models")).unwrap();
        std::fs::write(store.dir.join("qq.agent/models/tiny.gguf"), "weights").unwrap();
        let before = dir_size_bytes(&store.dir);
        let out = sizes(&store);
        assert!(out.contains("brain files:"), "{out}");
        assert!(out.contains("diary: 1 file(s)"), "{out}");
        assert!(out.contains("exports + backups: 2 file(s)"), "{out}");
        assert!(out.contains("QBits (own homes): 1 file(s)"), "{out}");
        assert!(out.contains("models: 1 file(s)"), "{out}");
        assert!(out.contains("total:"), "{out}");
        // Counts only: no paths, no file/QBit names leak.
        assert!(!out.contains(&store.dir.display().to_string()), "{out}");
        assert!(!out.contains("pip"), "{out}");
        assert!(!out.contains("keep.neurons"), "{out}");
        // Read-only: reporting changed nothing on disk.
        assert_eq!(dir_size_bytes(&store.dir), before);
    }

    #[test]
    fn doctor_lines_are_path_free_facts_for_the_app_card() {
        let store = temp_store("doctor-lines");
        let brain = store.load().unwrap();
        let lines = doctor_lines(&store, &brain);
        let joined = lines.join("\n");
        assert!(joined.contains("born: yes"), "{joined}");
        assert!(joined.contains("brain size:"), "{joined}");
        assert!(joined.contains("background file learning: false"), "{joined}");
        assert!(joined.contains("QBits: off (opt-in only at setup)"), "{joined}");
        assert!(joined.contains("autonomy: she decides"), "{joined}");
        // Safe for the app / LAN API: no filesystem paths, no ids.
        assert!(!joined.contains(&store.dir.display().to_string()), "{joined}");
        assert!(!joined.contains("device_id"), "{joined}");
    }

    #[test]
    fn doctor_link_check_row_counts_only_no_chunk_names() {
        let store = temp_store("doctor-links");
        let mut brain = store.load().unwrap();
        // Tidy first: the row is present and says so, read-only.
        let joined = doctor_lines(&store, &brain).join("\n");
        assert!(joined.contains("link check:"), "{joined}");
        assert!(joined.contains("links look tidy"), "{joined}");
        assert!(doctor(&store, &brain).contains("[ok] link check:"), "cli doctor row");
        // One dangling link: counted, flagged, but the chunk names
        // in check-links' examples never reach the app/LAN facts.
        brain.edges.insert(
            ("secretchunk".to_string(), "ghostchunk".to_string()), 1.0);
        let edges_before = brain.edges.len();
        let joined = doctor_lines(&store, &brain).join("\n");
        assert!(joined.contains("1 problem(s)"), "{joined}");
        assert!(joined.contains("nothing auto-fixed"), "{joined}");
        assert!(!joined.contains("secretchunk"), "{joined}");
        assert!(!joined.contains("ghostchunk"), "{joined}");
        let cli = doctor(&store, &brain);
        assert!(cli.contains("[!!] link check:"), "{cli}");
        assert!(!cli.contains("secretchunk"), "{cli}");
        // Read-only: reporting changed nothing in her brain.
        assert_eq!(brain.edges.len(), edges_before);
        assert_eq!(brain.check_links().problems(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn doctor_flags_loose_brain_permissions_read_only() {
        use std::os::unix::fs::PermissionsExt;
        let store = temp_store("perms");
        // Tighten everything setup made, then loosen one brain file.
        fn chmod_all(p: &Path, mode: u32) {
            let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode));
            if p.is_dir() {
                if let Ok(rd) = std::fs::read_dir(p) {
                    for e in rd.flatten() { chmod_all(&e.path(), if e.path().is_dir() { 0o700 } else { mode }); }
                }
            }
        }
        chmod_all(&store.dir, 0o600);
        // The root folder itself still needs owner execute to create the
        // loose test file; chmod_all above only tightened child folders.
        std::fs::set_permissions(&store.dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(loose_permission_paths(&store.dir).is_empty());
        let brain_file = store.dir.join("loose-note.txt");
        std::fs::write(&brain_file, "secret-ish").unwrap();
        std::fs::set_permissions(&brain_file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let loose = loose_permission_paths(&store.dir);
        assert_eq!(loose, vec![brain_file.clone()]);
        let brain = store.load().unwrap();
        let report = doctor(&store, &brain);
        assert!(report.contains("[!!] brain file permissions"), "{report}");
        assert!(report.contains("never chmods silently"));
        // Read-only: contents and mode untouched by the check.
        assert_eq!(std::fs::read_to_string(&brain_file).unwrap(), "secret-ish");
        assert_eq!(std::fs::metadata(&brain_file).unwrap().permissions().mode() & 0o777, 0o644);
        chmod_all(&store.dir, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn doctor_reports_each_qbit_home_permissions_separately() {
        use std::os::unix::fs::PermissionsExt;
        let store = temp_store("qbit-perms");
        // Two existing sibling homes (data stays even though QBits
        // are off here): pip has one loose file, mochi is tight.
        for (name, loose) in [("pip", true), ("mochi", false)] {
            let qdir = crate::qbits::qbit_dir(&store, name);
            std::fs::create_dir_all(&qdir).unwrap();
            std::fs::set_permissions(store.dir.join("qbits"), std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::set_permissions(&qdir, std::fs::Permissions::from_mode(0o700)).unwrap();
            let id = qdir.join(".qumi");
            std::fs::write(&id, format!("name={name}\nkind=qbit\n")).unwrap();
            std::fs::set_permissions(&id, std::fs::Permissions::from_mode(if loose { 0o644 } else { 0o600 })).unwrap();
        }
        let brain = store.load().unwrap();
        let report = doctor(&store, &brain);
        assert!(report.contains("[!!] QBit pip home permissions: 1 path(s)"), "{report}");
        assert!(report.contains("[ok] QBit mochi home permissions: only you"), "{report}");
        assert!(report.contains("existing sibling data left untouched (mochi, pip)"), "{report}");
        // Read-only: pip's loose mode is reported, never fixed silently.
        let pip_id = crate::qbits::qbit_dir(&store, "pip").join(".qumi");
        assert_eq!(std::fs::metadata(&pip_id).unwrap().permissions().mode() & 0o777, 0o644);
    }

    #[test]
    fn ram_budget_math() {
        if let (Some(total), Some(budget)) = (total_ram_mb(), ram_budget_mb(40)) {
            assert_eq!(budget, total * 40 / 100);
            assert!(budget < total);
        }
    }
}

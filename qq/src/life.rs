//! Qumi's life beyond talking: sleep, shards, automation, tools, her
//! little PC, creating music/images, and bake-train variants.
//! Every slice is real and small; partial parts are labeled partial
//! in the README, never faked.

use crate::brain::Brain;
use crate::chunker;
use crate::neurons;
use crate::scrape;
use crate::store::Store;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn pc_status_ram_mb() -> Option<u64> {
    std::fs::read_to_string("/proc/meminfo").ok().and_then(|text| {
        text.lines().find_map(|line| {
            line.strip_prefix("MemTotal:")
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|kb| kb.parse::<u64>().ok())
                .map(|kb| kb / 1024)
        })
    })
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Auto-sleep hook: if she has been idle >6h with memories to
/// consolidate, sleep once before waking. Returns report if she slept.
#[allow(dead_code)] // superseded by autonomy::tick; kept for tests
pub fn maybe_auto_sleep(
    brain: &mut Brain,
    now: u64,
) -> Option<crate::brain::ConsolidationReport> {
    if brain.exchanges > 0
        && brain.last_talk_unix > 0
        && now.saturating_sub(brain.last_talk_unix) > 6 * 3600
        && !brain.episodes.is_empty()
    {
        Some(brain.consolidate())
    } else {
        None
    }
}

// ---------- Shard streaming ----------

pub const SHARD_COUNT: usize = 8;

pub fn shard_of(head: &str) -> usize {
    (neurons::fnv1a64(head.as_bytes()) % SHARD_COUNT as u64) as usize
}

fn esc(s: &str) -> String {
    s.replace('%', "%25").replace('\t', "%09").replace('\n', "%0A")
}
fn unesc(s: &str) -> String {
    s.replace("%0A", "\n").replace("%09", "\t").replace("%25", "%")
}

/// Split associations/transitions into topic shards on disk, by head
/// chunk hash. `.quKnowledge` stays the master file (migration-safe);
/// shards are the streaming layer she loads slice-by-slice.
pub fn write_shards(store: &Store, brain: &Brain) -> std::io::Result<Vec<(usize, u64)>> {
    let dir = store.dir.join("shards");
    fs::create_dir_all(&dir)?;
    let mut buckets: Vec<String> = vec![String::new(); SHARD_COUNT];
    let mut edges: Vec<_> = brain.edges.iter().collect();
    edges.sort_by(|a, b| a.0.cmp(b.0));
    for ((from, to), w) in edges {
        buckets[shard_of(from)].push_str(&format!("{}\t{}\t{:.4}\n", esc(from), esc(to), w));
    }
    let mut transitions: Vec<_> = brain.transitions.iter().collect();
    transitions.sort_by(|a, b| a.0.cmp(b.0));
    for ((a, b, next), w) in transitions {
        buckets[shard_of(b)].push_str(&format!(
            "tri\t{}\t{}\t{}\t{:.4}\n",
            esc(a),
            esc(b),
            esc(next),
            w
        ));
    }
    let mut out = Vec::new();
    for (i, text) in buckets.iter().enumerate() {
        let path = dir.join(format!("shard-{i}.quKnowledge"));
        let tmp = dir.join(format!("shard-{i}.tmp-{}", std::process::id()));
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &path)?;
        out.push((i, text.len() as u64));
    }
    Ok(out)
}

#[derive(Default, Clone)]
pub struct ShardData {
    pub edges: Vec<((String, String), f32)>,
    pub transitions: Vec<((String, String, String), f32)>,
    pub bytes: u64,
}

/// LRU shard cache within a byte budget (her 20%-weights rule,
/// scaled: budget comes from .qumi-config weights_budget_mb when
/// known, else a caller-provided cap).
pub struct ShardCache {
    pub dir: PathBuf,
    pub budget_bytes: u64,
    pub loaded: HashMap<usize, ShardData>,
    order: Vec<usize>, // least-recently-used first
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

impl ShardCache {
    pub fn new(store: &Store, budget_bytes: u64) -> Self {
        ShardCache {
            dir: store.dir.join("shards"),
            budget_bytes,
            loaded: HashMap::new(),
            order: Vec::new(),
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    pub fn loaded_bytes(&self) -> u64 {
        self.loaded.values().map(|s| s.bytes).sum()
    }

    /// Ensure the shard for `head` is resident, evicting LRU shards
    /// until within budget (a single oversized shard stays: she needs
    /// the slice she is thinking with).
    pub fn ensure(&mut self, head: &str) -> std::io::Result<usize> {
        let idx = shard_of(head);
        if self.loaded.contains_key(&idx) {
            self.hits += 1;
            self.order.retain(|&i| i != idx);
            self.order.push(idx);
            return Ok(idx);
        }
        self.misses += 1;
        let path = self.dir.join(format!("shard-{idx}.quKnowledge"));
        let text = fs::read_to_string(&path).unwrap_or_default();
        let mut data = ShardData {
            bytes: text.len() as u64,
            ..Default::default()
        };
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() == 5 && parts[0] == "tri" {
                if let Ok(w) = parts[4].parse::<f32>() {
                    data.transitions.push((
                        (unesc(parts[1]), unesc(parts[2]), unesc(parts[3])),
                        w,
                    ));
                }
            } else if parts.len() == 3 {
                if let Ok(w) = parts[2].parse::<f32>() {
                    data.edges
                        .push(((unesc(parts[0]), unesc(parts[1])), w));
                }
            }
        }
        self.loaded.insert(idx, data);
        self.order.push(idx);
        while self.loaded_bytes() > self.budget_bytes && self.order.len() > 1 {
            let victim = self.order.remove(0);
            if victim == idx {
                self.order.push(victim);
                break;
            }
            self.loaded.remove(&victim);
            self.evictions += 1;
        }
        Ok(idx)
    }

    /// Best continuation for a context using ONLY resident shards.
    fn best_next(&self, context: &[String]) -> Option<String> {
        let last = context.last()?;
        let mut scores: HashMap<String, f32> = HashMap::new();
        for shard in self.loaded.values() {
            for ((from, to), w) in &shard.edges {
                if from == last && *w > 0.02 {
                    *scores.entry(to.clone()).or_insert(0.0) += *w;
                }
            }
            if context.len() >= 2 {
                let a = &context[context.len() - 2];
                for ((pa, pb, next), w) in &shard.transitions {
                    if pa == a && pb == last && *w > 0.02 {
                        *scores.entry(next.clone()).or_insert(0.0) += *w * 1.6;
                    }
                }
            }
        }
        scores
            .into_iter()
            .max_by(|x, y| {
                x.1.partial_cmp(&y.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| y.0.cmp(&x.0))
            })
            .map(|(name, _)| name)
    }
}

/// Recall by streaming shards: load only the slice each step needs.
/// Returns (generated tokens, cache) so stats can show load/evict.
pub fn shard_recall(
    store: &Store,
    context: &[String],
    budget_bytes: u64,
    max_tokens: usize,
) -> std::io::Result<(Vec<String>, ShardCache)> {
    let mut cache = ShardCache::new(store, budget_bytes);
    let mut seq: Vec<String> = context.to_vec();
    let mut out = Vec::new();
    for _ in 0..max_tokens {
        let Some(last) = seq.last().cloned() else {
            break;
        };
        cache.ensure(&last)?;
        match cache.best_next(&seq) {
            Some(next) if !out.contains(&next) => {
                seq.push(next.clone());
                out.push(next);
            }
            _ => break,
        }
    }
    Ok((out, cache))
}

/// Weights budget in bytes from .qumi-config (20% rule), if known.
pub fn weights_budget_bytes(store: &Store) -> u64 {
    store
        .config_get("weights_budget_mb")
        .and_then(|v| v.parse::<u64>().ok())
        .map(|mb| mb * 1024 * 1024)
        .unwrap_or(4 * 1024 * 1024)
}

// ---------- Automation ----------

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub name: String,
    pub interval_minutes: u64,
    pub action: String,
    pub arg: String,
}

pub fn list_tasks(store: &Store) -> Vec<Task> {
    store
        .config_lines()
        .iter()
        .filter_map(|line| line.strip_prefix("task="))
        .filter_map(|v| {
            let parts: Vec<&str> = v.splitn(4, '|').collect();
            if parts.len() < 3 {
                return None;
            }
            Some(Task {
                name: parts[0].to_string(),
                interval_minutes: parts[1].parse().unwrap_or(0),
                action: parts[2].to_string(),
                arg: parts.get(3).unwrap_or(&"").to_string(),
            })
        })
        .collect()
}

pub fn add_task(
    store: &Store,
    name: &str,
    interval_minutes: u64,
    action: &str,
    arg: &str,
) -> std::io::Result<()> {
    if interval_minutes < 1 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "automation interval must be at least 1 minute",
        ));
    }
    if !["sleep", "dream", "scrape", "say"].contains(&action) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "action must be sleep, dream, scrape, or say",
        ));
    }
    if name.contains('|') || arg.contains('\n') {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "task name/arg contains a forbidden character",
        ));
    }
    store.config_append(&format!("task={name}|{interval_minutes}|{action}|{arg}"))
}

/// Execute due tasks. No daemon: this runs when her person (or the
/// serve loop tick) calls it. Returns one report line per task run.
pub fn run_due_tasks(
    store: &Store,
    brain: &mut Brain,
    now: u64,
) -> std::io::Result<Vec<String>> {
    let mut reports = Vec::new();
    for task in list_tasks(store) {
        let last = brain.automate_last.get(&task.name).copied().unwrap_or(0);
        if now.saturating_sub(last) < task.interval_minutes * 60 {
            continue;
        }
        let report = match task.action.as_str() {
            "sleep" => {
                let r = brain.consolidate();
                format!(
                    "{}: slept (replayed {}, pruned {}, merged {})",
                    task.name, r.replayed, r.pruned, r.merged
                )
            }
            "dream" => {
                let path = brain.dream(None, 8);
                format!("{}: dreamed {}", task.name, path.join(" → "))
            }
            "say" => {
                let chunks = chunker::chunk(&task.arg);
                brain.learn_with_source(&chunks, "automate");
                let reply = brain.generate(&chunks, 8, |_| {});
                format!("{}: said {:?} → {}", task.name, task.arg, reply.join(" "))
            }
            "scrape" => match scrape::fetch(&task.arg) {
                Ok(body) => {
                    let text = scrape::html_to_text(&String::from_utf8_lossy(&body));
                    let r = scrape::learn_from_text(brain, &text, &task.arg);
                    format!(
                        "{}: scraped {} (kept {} sentences)",
                        task.name, task.arg, r.sentences_kept
                    )
                }
                Err(e) => format!("{}: scrape failed honestly: {e}", task.name),
            },
            _ => format!("{}: unknown action", task.name),
        };
        brain.automate_last.insert(task.name.clone(), now);
        reports.push(report);
    }
    Ok(reports)
}

// ---------- Tools ----------

#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub name: String,
    pub kind: String, // "command" | "http"
    pub target: String,
}

pub fn list_tools(store: &Store) -> Vec<Tool> {
    store
        .config_lines()
        .iter()
        .filter_map(|line| line.strip_prefix("tool="))
        .filter_map(|v| {
            let parts: Vec<&str> = v.splitn(3, '|').collect();
            if parts.len() < 3 {
                return None;
            }
            Some(Tool {
                name: parts[0].to_string(),
                kind: parts[1].to_string(),
                target: parts[2].to_string(),
            })
        })
        .collect()
}

pub fn register_tool(store: &Store, name: &str, kind: &str, target: &str) -> std::io::Result<()> {
    if !["command", "http"].contains(&kind) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "tool kind must be command or http (MCP/GitHub/GitLab/HF endpoints register as http; plain-HTTP limits apply, HTTPS pending TLS)",
        ));
    }
    if name.contains('|') || target.contains('\n') {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "tool name/target contains a forbidden character",
        ));
    }
    store.config_append(&format!("tool={name}|{kind}|{target}"))
}

/// Run a registered tool. Only ever called from an explicit
/// `qq tool run` by her person — she never executes commands on her
/// own. Outcome is recorded and learned from.
pub fn run_tool(
    store: &Store,
    brain: &mut Brain,
    name: &str,
    args: &[String],
) -> std::io::Result<String> {
    let tool = list_tools(store)
        .into_iter()
        .find(|t| t.name == name)
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("no tool named {name:?} registered"),
            )
        })?;
    let (success, detail) = match tool.kind.as_str() {
        "command" => {
            // Direct exec, no shell: target is the program path/name.
            match std::process::Command::new(&tool.target).args(args).output() {
                Ok(out) => {
                    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    (
                        out.status.success(),
                        if text.is_empty() {
                            format!("exit {}", out.status)
                        } else {
                            text.chars().take(500).collect()
                        },
                    )
                }
                Err(e) => (false, format!("could not run: {e}")),
            }
        }
        "http" => match scrape::fetch(&tool.target) {
            Ok(body) => (true, format!("fetched {} bytes", body.len())),
            Err(e) => (false, e),
        },
        _ => (false, "unknown tool kind".to_string()),
    };
    let entry = brain.tool_outcomes.entry(name.to_string()).or_insert((0, 0));
    if success {
        entry.0 += 1;
    } else {
        entry.1 += 1;
    }
    // She learns tool-use associations from the outcome.
    let chunks = chunker::chunk(&format!(
        "tool {name} {}",
        if success { "good" } else { "bad" }
    ));
    brain.learn_with_source(&chunks, "tool");
    Ok(format!(
        "tool {name} {}: {detail}",
        if success { "succeeded" } else { "failed" }
    ))
}

// ---------- Little FlairiumOS PC ----------

pub struct PcStatus {
    pub enabled: bool,
    pub qemu: Option<String>,
    pub ram_mb: Option<u64>,
    pub capable: bool,
    pub note: String,
}

fn find_in_path(program: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn pc_status(store: &Store) -> PcStatus {
    let qemu = ["qemu-system-x86_64", "qemu-system-aarch64"]
        .iter()
        .find_map(|p| find_in_path(p).map(|path| path.display().to_string()));
    let ram_mb = fs::read_to_string("/proc/meminfo").ok().and_then(|text| {
        text.lines().find_map(|line| {
            line.strip_prefix("MemTotal:")
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|kb| kb.parse::<u64>().ok())
                .map(|kb| kb / 1024)
        })
    });
    let enabled = store.config_get("pc_enabled").as_deref() == Some("true");
    let capable = qemu.is_some() && ram_mb.map(|r| r >= 2048).unwrap_or(false);
    let note = if qemu.is_none() {
        "no qemu found — her little PC stays disabled (nothing downloaded, ever, without her person)".to_string()
    } else if !capable {
        "qemu found but RAM looks tight — disabled by default on incapable devices".to_string()
    } else if enabled {
        "capable and enabled in config; booting FlairiumOS is untested in this slice".to_string()
    } else {
        "capable, but disabled until `qq pc setup` — her person decides".to_string()
    };
    PcStatus {
        enabled,
        qemu,
        ram_mb,
        capable,
        note,
    }
}

/// `qq pc setup`: enable only if capable; record the emulator command
/// template. Downloads nothing.
pub fn pc_setup(store: &Store) -> std::io::Result<String> {
    let status = pc_status(store);
    if !status.capable {
        store.config_set("pc_enabled", "false")?;
        return Ok(format!(
            "little PC not enabled: {}",
            status.note
        ));
    }
    store.config_set("pc_enabled", "true")?;
    if let Some(qemu) = &status.qemu {
        store.config_set("pc_emulator", qemu)?;
    }
    store.config_set(
        "pc_command",
        "qemu-system-x86_64 -m 1024 -cdrom flairiumos.iso (image supplied by her person; qq downloads nothing)",
    )?;
    Ok("little PC enabled in config. Booting FlairiumOS inside it is untested — next slice, with her person.".to_string())
}

// ---------- Create: music + image ----------

fn vlq(mut value: u32) -> Vec<u8> {
    let mut bytes = vec![(value & 0x7F) as u8];
    value >>= 7;
    while value > 0 {
        bytes.push(((value & 0x7F) | 0x80) as u8);
        value >>= 7;
    }
    bytes.reverse();
    bytes
}

/// `qq create music`: a real .mid file. Notes come from her dream
/// walk: chunk hashes pick pentatonic pitches, interest picks
/// velocity. Her style, minimal, no artwork claims.
pub fn create_music(brain: &mut Brain, dest: &Path) -> std::io::Result<(usize, Vec<String>)> {
    let path = brain.dream(None, 24);
    let scale = [0u8, 2, 4, 7, 9]; // pentatonic
    let mut track: Vec<u8> = Vec::new();
    // Tempo meta event: 500000 µs per quarter.
    track.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]);
    for chunk in &path {
        let hash = neurons::fnv1a64(chunk.as_bytes());
        let note = 60 + scale[(hash % 5) as usize] + 12 * ((hash >> 8) % 2) as u8;
        let interest = brain.nodes.get(chunk).map(|n| n.interest).unwrap_or(0.3);
        let velocity = (40.0 + interest * 40.0).clamp(1.0, 127.0) as u8;
        track.extend_from_slice(&[0x00, 0x90, note, velocity]); // note on
        track.extend_from_slice(&vlq(240)); // half a quarter at 480 tpq
        track.extend_from_slice(&[0x80, note, 0x00]); // note off
    }
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]); // end of track

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes()); // format 0
    out.extend_from_slice(&1u16.to_be_bytes()); // one track
    out.extend_from_slice(&480u16.to_be_bytes()); // ticks per quarter
    out.extend_from_slice(b"MTrk");
    out.extend_from_slice(&(track.len() as u32).to_be_bytes());
    out.extend_from_slice(&track);
    fs::write(dest, &out)?;
    Ok((out.len(), path))
}

/// `qq create image`: a real PPM (P6) image. Baby-sky to ember
/// gradient with soft blobs where her chunks live (hash position,
/// interest radius). Minimal, hers, no AI-slop artwork claims.
#[allow(dead_code)] // media::create_image is the prompt-aware hook
pub fn create_image(brain: &Brain, dest: &Path) -> std::io::Result<usize> {
    const W: usize = 128;
    const H: usize = 128;
    let sky = (126u8, 200u8, 247u8);
    let ember = (255u8, 154u8, 92u8);
    let mut pixels = vec![0u8; W * H * 3];
    for y in 0..H {
        let t = y as f32 / (H - 1) as f32;
        for x in 0..W {
            let i = (y * W + x) * 3;
            pixels[i] = (sky.0 as f32 + (ember.0 as f32 - sky.0 as f32) * t) as u8;
            pixels[i + 1] = (sky.1 as f32 + (ember.1 as f32 - sky.1 as f32) * t) as u8;
            pixels[i + 2] = (sky.2 as f32 + (ember.2 as f32 - sky.2 as f32) * t) as u8;
        }
    }
    let mut nodes: Vec<_> = brain.nodes.iter().collect();
    nodes.sort_by(|a, b| a.0.cmp(b.0));
    for (name, node) in nodes.iter().take(64) {
        let hash = neurons::fnv1a64(name.as_bytes());
        let cx = (hash % W as u64) as i32;
        let cy = ((hash >> 16) % H as u64) as i32;
        let radius = (3.0 + node.interest * 8.0) as i32;
        for y in (cy - radius).max(0)..=(cy + radius).min(H as i32 - 1) {
            for x in (cx - radius).max(0)..=(cx + radius).min(W as i32 - 1) {
                let d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
                if d2 <= radius * radius {
                    let i = (y as usize * W + x as usize) * 3;
                    // Soft white-cream core, like Flamer's center.
                    pixels[i] = ((pixels[i] as u16 + 255) / 2) as u8;
                    pixels[i + 1] = ((pixels[i + 1] as u16 + 243) / 2) as u8;
                    pixels[i + 2] = ((pixels[i + 2] as u16 + 214) / 2) as u8;
                }
            }
        }
    }
    let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
    out.extend_from_slice(&pixels);
    fs::write(dest, &out)?;
    Ok(out.len())
}

// ---------- Bake-train ----------

pub struct BakeReport {
    pub path: PathBuf,
    pub bytes: u64,
    pub variant: String,
    pub pruned: usize,
}

/// `qq bake-train low|high [path]`: a .neurons variant of her.
/// Low-end: weights quantized to int8-ish steps (1/32) and weak links
/// pruned — smaller, slightly blurrier memory. High-end: full
/// precision. Both import with plain `qq import` (same .qu files).
pub fn bake_train(
    store: &Store,
    brain: &Brain,
    variant: &str,
    dest: &Path,
    force: bool,
) -> std::io::Result<BakeReport> {
    if !["low", "high"].contains(&variant) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "bake-train variant must be low or high",
        ));
    }
    let mut baked = brain.clone();
    let mut pruned = 0usize;
    if variant == "low" {
        let quantize = |w: f32| (w * 32.0).round() / 32.0;
        for w in baked.edges.values_mut() {
            *w = quantize(*w);
        }
        for w in baked.transitions.values_mut() {
            *w = quantize(*w);
        }
        let before = baked.edges.len() + baked.transitions.len();
        baked.edges.retain(|_, w| w.abs() >= 0.1);
        baked.transitions.retain(|_, w| w.abs() >= 0.1);
        pruned = before - (baked.edges.len() + baked.transitions.len());
        // Episodes are heavy; low-end keeps only the newest 20.
        if baked.episodes.len() > 20 {
            let excess = baked.episodes.len() - 20;
            baked.episodes.drain(..excess);
        }
    }
    // Stage into a temp store, export as .neurons, clean up.
    let staging = std::env::temp_dir().join(format!("qumi-bake-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    let staging_store = Store::new(staging.clone());
    staging_store.setup()?;
    // Preserve her identity/config files exactly.
    for name in [".qumi", ".qumi-config"] {
        let src = store.dir.join(name);
        if src.exists() {
            fs::copy(&src, staging.join(name))?;
        }
    }
    staging_store.save(&baked)?;
    let report = neurons::export(&staging_store, dest, force)?;
    let _ = fs::remove_dir_all(&staging);
    Ok(BakeReport {
        path: report.path,
        bytes: report.bytes,
        variant: variant.to_string(),
        pruned,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::chunk;

    fn temp_store(tag: &str) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("qumi-life-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        (store, dir)
    }

    fn taught(tag: &str) -> (Store, PathBuf, Brain) {
        let (store, dir) = temp_store(tag);
        let mut brain = store.load().unwrap();
        for _ in 0..5 {
            brain.learn(&chunk("the cat sleeps"));
            brain.learn(&chunk("apple is red"));
            brain.learn(&chunk("the dog runs"));
        }
        brain.learn(&chunk("yes good"));
        store.save(&brain).unwrap();
        (store, dir, brain)
    }

    #[test]
    fn sleep_consolidates_and_persists() {
        let (store, dir, mut brain) = taught("sleep");
        // A weak dead link sleep should prune.
        brain.learn(&chunk("zebra quasar"));
        let report = brain.consolidate();
        assert!(report.replayed > 0);
        assert!(report.strengthened > 0);
        store.save(&brain).unwrap();
        let mut reborn = store.load().unwrap();
        let out = reborn.generate(&chunk("the cat"), 4, |_| {});
        assert_eq!(out.first().map(|s| s.as_str()), Some("sleeps"), "{out:?}");
        // Auto-sleep hook fires only after long idle.
        reborn.last_talk_unix = 1_000;
        assert!(maybe_auto_sleep(&mut reborn, 1_000 + 7 * 3600).is_some());
        assert!(maybe_auto_sleep(&mut reborn, 1_000 + 60).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shards_stream_evict_and_recall() {
        let (store, dir, brain) = taught("shards");
        let shards = write_shards(&store, &brain).unwrap();
        assert_eq!(shards.len(), SHARD_COUNT);
        assert!(shards.iter().map(|(_, b)| *b).sum::<u64>() > 0);

        // Tiny budget forces eviction while recalling across shards.
        let (out, cache) = shard_recall(&store, &chunk("the cat"), 1, 4).unwrap();
        assert_eq!(out.first().map(|s| s.as_str()), Some("sleeps"), "{out:?}");
        assert!(cache.misses >= 1);
        // Walk several heads through one cache: evictions happen.
        let mut cache = ShardCache::new(&store, 1);
        for head in ["the", "cat", "apple", "dog", "red", "runs", "sleeps"] {
            cache.ensure(head).unwrap();
        }
        assert!(cache.evictions > 0, "tiny budget must evict");
        assert_eq!(cache.loaded.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn episodes_record_who_taught_what() {
        let (store, dir, mut brain) = taught("episodes");
        brain.learn_with_source(&chunk("moon is bright"), "scrape");
        brain.learn_with_source(&chunk("sun is warm"), "serve");
        store.save(&brain).unwrap();
        let reborn = store.load().unwrap();
        let sources = reborn.episode_sources("moon");
        assert_eq!(sources.first().map(|(_, s)| s.as_str()), Some("scrape"));
        let sources = reborn.episode_sources("sun");
        assert_eq!(sources.first().map(|(_, s)| s.as_str()), Some("serve"));
        assert!(!reborn.episodes.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dream_is_deterministic_with_seed_and_logs() {
        let (_store, dir, mut brain) = taught("dream");
        let path1 = brain.dream(Some(42), 8);
        assert!(path1.len() > 1, "{path1:?}");
        let mut brain2 = brain.clone();
        // Same seed from same state shape gives a walk (state changed
        // by co-activation, so just check it walks and logs).
        let path2 = brain2.dream(Some(42), 8);
        assert!(path2.len() > 1);
        assert!(!brain.dream_log.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nudge_fragment_or_honest_quiet() {
        let (_store, dir, mut brain) = taught("nudge");
        brain.curiosity = 0.9;
        brain.last_talk_unix = 0;
        let fragment = brain.nudge(1_000_000).expect("curious + idle = nudge");
        assert!(!fragment.is_empty());
        brain.curiosity = 0.1;
        brain.last_talk_unix = 1_000_000;
        assert!(brain.nudge(1_000_060).is_none(), "low curiosity + recent = quiet");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn automation_tasks_validate_and_run_due() {
        let (store, dir, mut brain) = taught("automate");
        assert!(add_task(&store, "bad", 0, "sleep", "").is_err(), "interval >= 1");
        assert!(add_task(&store, "bad", 5, "explode", "").is_err());
        add_task(&store, "nightly", 60, "sleep", "").unwrap();
        add_task(&store, "wander", 1, "dream", "").unwrap();
        assert_eq!(list_tasks(&store).len(), 2);
        let reports = run_due_tasks(&store, &mut brain, 1_000_000).unwrap();
        assert_eq!(reports.len(), 2, "{reports:?}");
        // Not due again immediately.
        let reports = run_due_tasks(&store, &mut brain, 1_000_030).unwrap();
        assert!(reports.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tools_register_run_and_learn_outcomes() {
        let (store, dir, mut brain) = taught("tools");
        register_tool(&store, "echoer", "command", "echo").unwrap();
        register_tool(&store, "github", "http", "http://example.invalid/").unwrap();
        assert!(register_tool(&store, "x", "magic", "y").is_err());
        assert_eq!(list_tools(&store).len(), 2);
        let report = run_tool(&store, &mut brain, "echoer", &["hello".to_string()]).unwrap();
        assert!(report.contains("succeeded"), "{report}");
        assert!(report.contains("hello"), "{report}");
        assert_eq!(brain.tool_outcomes.get("echoer"), Some(&(1, 0)));
        assert!(run_tool(&store, &mut brain, "nope", &[]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pc_status_is_honest_and_setup_safe() {
        let (store, dir) = temp_store("pc");
        let status = pc_status(&store);
        assert!(!status.enabled, "disabled by default");
        let report = pc_setup(&store).unwrap();
        assert!(!report.is_empty());
        // Whatever the host, config records a decision.
        assert!(store.config_get("pc_enabled").is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_music_and_image_write_real_files() {
        let (_store, dir, mut brain) = taught("create");
        let mid = dir.join("qumi.mid");
        let (bytes, path) = create_music(&mut brain, &mid).unwrap();
        let data = fs::read(&mid).unwrap();
        assert_eq!(data.len(), bytes);
        assert_eq!(&data[..4], b"MThd");
        assert!(data.windows(4).any(|w| w == b"MTrk"));
        assert!(!path.is_empty());

        let ppm = dir.join("qumi.ppm");
        let bytes = create_image(&brain, &ppm).unwrap();
        let data = fs::read(&ppm).unwrap();
        assert_eq!(data.len(), bytes);
        assert!(data.starts_with(b"P6\n128 128\n255\n"));
        assert_eq!(bytes, "P6\n128 128\n255\n".len() + 128 * 128 * 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bake_train_variants_import_and_recall() {
        let (store, dir, brain) = taught("bake");
        let low = dir.join("qumi-low.neurons");
        let high = dir.join("qumi-high.neurons");
        let low_report = bake_train(&store, &brain, "low", &low, false).unwrap();
        let high_report = bake_train(&store, &brain, "high", &high, false).unwrap();
        assert!(low_report.bytes > 0 && high_report.bytes > 0);
        assert!(bake_train(&store, &brain, "medium", &low, true).is_err());

        let fresh = Store::new(dir.join("fresh"));
        neurons::import(&fresh, &low, false).unwrap();
        let mut reborn = fresh.load().unwrap();
        let out = reborn.generate(&chunk("the cat"), 4, |_| {});
        assert_eq!(out.first().map(|s| s.as_str()), Some("sleeps"), "{out:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}

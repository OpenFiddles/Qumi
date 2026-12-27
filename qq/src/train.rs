//! Training UI core: feed her a huge text and she doesn't suffer.
//!
//! Streaming, memory-bounded learning: text is read block-wise and
//! learned sentence-by-sentence, never loaded whole. Progress is
//! checkpointed into .quMath (via brain.train_state) and a heartbeat
//! file, so interruption — Ctrl-C, kill, device lockup — resumes
//! where she left off instead of starting over or corrupting her.
//!
//! Watchdog: limits on training seconds, chunks/sec throttle, new
//! associations, and RSS (Linux/Android /proc/self/status). If a
//! limit is hit, or her person cancels (`qq train --cancel` or the
//! GUI cancel button), training stops itself cleanly and writes a
//! plain report saying WHY it stopped, what she learned, and where
//! it checkpointed. `qq train --status` shows that report and
//! detects a stale heartbeat (killed / locked up) honestly.

use crate::brain::Brain;
use crate::chunker::chunk;
use crate::life::now_unix;
use crate::store::Store;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct TrainLimits {
    /// 0 = no limit.
    pub max_seconds: u64,
    /// 0 = no throttle.
    pub max_chunks_per_sec: u64,
    /// 0 = no limit. Growth cap so a huge text can't bloat her.
    pub max_new_associations: usize,
    /// 0 = no limit. New vocabulary chunks cap per run (v0.6.1).
    pub max_new_chunks: usize,
    /// 0 = no limit. Total chunks learned cap per run (v0.6.1).
    pub max_chunks_learned: usize,
    /// 0 = no limit. RSS cap in MB (where /proc is available).
    pub max_rss_mb: u64,
    pub checkpoint_every_sentences: usize,
    /// Worker threads for parallel sentence chunking (config
    /// cpu_threads; "all" = every core). Learning itself stays
    /// sequential in order — turn links depend on order — but
    /// chunking (the CPU-heavy preprocessing) fans out.
    pub threads: usize,
}

impl Default for TrainLimits {
    fn default() -> Self {
        // v0.6.1 phone-safe defaults. v0.6 allowed 20k new
        // associations + 512MB RSS + 1h PER UPLOAD CHUNK, and every
        // GUI chunk/file reset the budget — several files in a row
        // blew straight past what a cheap TCL can hold (OOM kill).
        TrainLimits {
            max_seconds: 900,
            max_chunks_per_sec: 6000,
            max_new_associations: 8_000,
            max_new_chunks: 4_000,
            max_chunks_learned: 80_000,
            max_rss_mb: 256,
            checkpoint_every_sentences: 200,
            threads: crate::config::available_cores(),
        }
    }
}

impl TrainLimits {
    /// Limits from .qumi-config train_* keys, defaults otherwise.
    pub fn from_config(store: &Store) -> Self {
        let mut limits = TrainLimits::default();
        let get = |k: &str| store.config_get(k).and_then(|v| v.parse::<u64>().ok());
        if let Some(v) = get("train_max_seconds") {
            limits.max_seconds = v;
        }
        if let Some(v) = get("train_max_chunks_per_sec") {
            limits.max_chunks_per_sec = v;
        }
        if let Some(v) = get("train_max_new_associations") {
            limits.max_new_associations = v as usize;
        }
        if let Some(v) = get("train_max_rss_mb") {
            limits.max_rss_mb = v;
        }
        if let Some(v) = get("train_max_new_chunks") {
            limits.max_new_chunks = v as usize;
        }
        if let Some(v) = get("train_max_chunks_learned") {
            limits.max_chunks_learned = v as usize;
        }
        if let Some(v) = get("train_checkpoint_every") {
            limits.checkpoint_every_sentences = (v as usize).max(1);
        }
        limits.threads = crate::config::resolve_threads(store);
        limits
    }

    /// Clamp to phone-safe ceilings no matter what config says.
    /// Used by the serve/upload path (her phone).
    pub fn phone_safe(mut self) -> Self {
        let d = TrainLimits::default();
        if self.max_seconds == 0 || self.max_seconds > d.max_seconds {
            self.max_seconds = d.max_seconds;
        }
        if self.max_new_associations == 0 || self.max_new_associations > d.max_new_associations {
            self.max_new_associations = d.max_new_associations;
        }
        if self.max_new_chunks == 0 || self.max_new_chunks > d.max_new_chunks {
            self.max_new_chunks = d.max_new_chunks;
        }
        if self.max_chunks_learned == 0 || self.max_chunks_learned > d.max_chunks_learned {
            self.max_chunks_learned = d.max_chunks_learned;
        }
        if self.max_rss_mb == 0 || self.max_rss_mb > d.max_rss_mb {
            self.max_rss_mb = d.max_rss_mb;
        }
        if self.max_chunks_per_sec == 0 || self.max_chunks_per_sec > d.max_chunks_per_sec {
            self.max_chunks_per_sec = d.max_chunks_per_sec;
        }
        self.checkpoint_every_sentences = self.checkpoint_every_sentences.clamp(20, 500);
        // All cores the user asked for, capped so a phone doesn't
        // thrash itself swapping thread stacks.
        self.threads = self.threads.clamp(1, 16);
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct TrainProgress {
    pub source: String,
    pub bytes_total: Option<u64>,
    pub bytes_done: u64,
    pub sentences: usize,
    pub chunks_learned: usize,
    pub new_associations: usize,
    pub new_chunks: usize,
    pub elapsed_secs: f64,
    pub running: bool,
    pub stop_reason: String,
}

impl TrainProgress {
    pub fn rate_chunks_per_sec(&self) -> f64 {
        if self.elapsed_secs > 0.0 {
            self.chunks_learned as f64 / self.elapsed_secs
        } else {
            0.0
        }
    }
    pub fn eta_secs(&self) -> Option<f64> {
        let total = self.bytes_total?;
        if self.bytes_done == 0 || self.elapsed_secs == 0.0 || total <= self.bytes_done {
            return None;
        }
        let bytes_per_sec = self.bytes_done as f64 / self.elapsed_secs;
        Some((total - self.bytes_done) as f64 / bytes_per_sec)
    }
}

#[derive(Clone, Debug)]
pub struct TrainReport {
    pub progress: TrainProgress,
    pub resumed_from_bytes: u64,
    pub checkpoint_bytes: u64,
    pub pruned_during: usize,
    pub rss_mb: Option<u64>,
}

impl TrainReport {
    /// Plain report: why it stopped, what she learned, where it
    /// checkpointed. Shell words, not Qumi's — honest labels.
    pub fn to_text(&self) -> String {
        let p = &self.progress;
        format!(
            "source={}\nstop_reason={}\nbytes_done={}\nbytes_total={}\nresumed_from_bytes={}\ncheckpoint_bytes={}\nsentences={}\nchunks_learned={}\nnew_associations={}\nnew_chunks={}\npruned_during={}\nelapsed_secs={:.2}\nrss_mb={}\nfinished_unix={}\n",
            p.source,
            p.stop_reason,
            p.bytes_done,
            p.bytes_total.map(|b| b.to_string()).unwrap_or_else(|| "unknown".into()),
            self.resumed_from_bytes,
            self.checkpoint_bytes,
            p.sentences,
            p.chunks_learned,
            p.new_associations,
            p.new_chunks,
            self.pruned_during,
            p.elapsed_secs,
            self.rss_mb.map(|r| r.to_string()).unwrap_or_else(|| "unknown".into()),
            now_unix()
        )
    }
}

/// RSS in MB from /proc/self/status (Linux/Android/Termux), else None.
pub fn rss_mb() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024);
        }
    }
    None
}

fn heartbeat_path(store: &Store) -> PathBuf {
    store.dir.join("train-heartbeat.txt")
}
fn report_path(store: &Store) -> PathBuf {
    store.dir.join("train-report.txt")
}
fn cancel_path(store: &Store) -> PathBuf {
    store.dir.join("train-cancel.flag")
}

/// `qq train --cancel`: ask a running training to stop cleanly.
pub fn request_cancel(store: &Store) -> std::io::Result<()> {
    std::fs::create_dir_all(&store.dir)?;
    std::fs::write(cancel_path(store), format!("{}\n", now_unix()))
}

fn write_heartbeat(store: &Store, progress: &TrainProgress) {
    let _ = std::fs::write(
        heartbeat_path(store),
        format!(
            "unix={}\nsource={}\nbytes_done={}\nsentences={}\nchunks_learned={}\nrunning={}\n",
            now_unix(),
            progress.source,
            progress.bytes_done,
            progress.sentences,
            progress.chunks_learned,
            progress.running
        ),
    );
}

/// Checkpoint into .quMath via brain.train_state + save her files.
/// Checkpoint = source identity + byte offset + counts, enough to
/// resume a file training exactly where it stopped.
fn checkpoint(
    store: &Store,
    brain: &mut Brain,
    source_id: &str,
    bytes_done: u64,
    sentences: usize,
    chunks_learned: usize,
) -> std::io::Result<()> {
    brain.train_state.retain(|l| !l.starts_with("checkpoint|"));
    brain.train_state.push(format!(
        "checkpoint|{}|{}|{}|{}|{}",
        source_id.replace('|', "%7C"),
        bytes_done,
        sentences,
        chunks_learned,
        now_unix()
    ));
    store.save(brain)
}

/// Read her saved checkpoint: (source_id, byte offset).
pub fn saved_checkpoint(brain: &Brain) -> Option<(String, u64)> {
    brain.train_state.iter().rev().find_map(|line| {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() >= 3 && parts[0] == "checkpoint" {
            Some((
                parts[1].replace("%7C", "|"),
                parts[2].parse::<u64>().ok()?,
            ))
        } else {
            None
        }
    })
}

/// Split a text block into sentences, keeping a trailing partial
/// sentence in `carry` for the next block. Bounded: a carry longer
/// than 64KB is flushed as-is so memory stays capped.
fn split_sentences(block: &str, carry: &mut String, out: &mut Vec<String>) {
    carry.push_str(block);
    let mut start = 0;
    // v0.6.1: no per-block char_indices Vec allocation.
    let mut scan = 0usize;
    while scan < carry.len() {
        let ch = carry[scan..].chars().next().unwrap_or(' ');
        if matches!(ch, '.' | '!' | '?' | '\n') {
            let end = scan + ch.len_utf8();
            let sentence = carry[start..end].trim().to_string();
            if !sentence.is_empty() {
                out.push(sentence);
            }
            start = end;
        }
        scan += ch.len_utf8();
    }
    let rest = carry[start..].to_string();
    *carry = rest;
    if carry.len() > 64 * 1024 {
        let flushed = std::mem::take(carry);
        out.push(flushed);
    }
}

/// Chunk sentences in parallel across `threads` workers, keeping
/// order. Deterministic output regardless of thread count.
pub fn parallel_chunk_sentences(sentences: &[String], threads: usize) -> Vec<Vec<String>> {
    let threads = threads.clamp(1, 64).min(sentences.len().max(1));
    if threads <= 1 || sentences.len() < 8 {
        return sentences.iter().map(|s| chunk(s)).collect();
    }
    let chunk_size = sentences.len().div_ceil(threads);
    let parts: Vec<&[String]> = sentences.chunks(chunk_size).collect();
    let results: Vec<Vec<Vec<String>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = parts
            .iter()
            .map(|part| {
                scope.spawn(move || part.iter().map(|s| chunk(s)).collect::<Vec<_>>())
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    results.into_iter().flatten().collect()
}

/// Convert a downloaded dataset file's text into trainable text.
/// JSONL/JSON rows: extract text/content fields, or
/// instruction+output / question+answer / prompt+completion as
/// user:/qumi: pairs. CSV/TSV: keep cell text. Plain text passes
/// through. Returns (text, is_pairs).
pub fn dataset_text_to_trainable(raw: &str, filename: &str) -> (String, bool) {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".jsonl") || lower.ends_with(".json") {
        let mut pairs = String::new();
        let mut texts = String::new();
        for line in raw.lines() {
            let line = line.trim().trim_start_matches('[').trim_end_matches(']').trim_end_matches(',');
            if line.is_empty() || !line.starts_with('{') {
                continue;
            }
            let field = |keys: &[&str]| -> Option<String> {
                keys.iter().find_map(|k| json_string_field(line, k))
            };
            if let (Some(user), Some(answer)) = (
                field(&["instruction", "question", "prompt", "user", "input"]),
                field(&["output", "answer", "completion", "response", "qumi"]),
            ) {
                pairs.push_str(&format!("user: {user}\nqumi: {answer}\n"));
            } else if let Some(text) = field(&["text", "content", "sentence", "body"]) {
                texts.push_str(&text);
                texts.push('\n');
            }
        }
        if !pairs.is_empty() {
            return (pairs, true);
        }
        if !texts.is_empty() {
            return (texts, false);
        }
        return (String::new(), false);
    }
    if lower.ends_with(".csv") || lower.ends_with(".tsv") {
        let sep = if lower.ends_with(".tsv") { '\t' } else { ',' };
        let text = raw
            .lines()
            .skip(1) // header row
            .map(|l| l.split(sep).collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\n");
        return (text, false);
    }
    (raw.to_string(), false)
}

/// Extract one JSON string field value (handles common escapes).
fn json_string_field(line: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let rest = line.split(&pat).nth(1)?;
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Core streaming trainer over any reader. `bytes_total`/`start_offset`
/// are for progress + resume accounting. Cancel via flag or cancel file.
#[allow(clippy::too_many_arguments)]
pub fn train_reader<R: Read>(
    store: &Store,
    brain: &mut Brain,
    mut reader: R,
    source: &str,
    source_id: &str,
    bytes_total: Option<u64>,
    start_offset: u64,
    limits: &TrainLimits,
    cancel: Option<&AtomicBool>,
    mut on_progress: impl FnMut(&TrainProgress),
) -> std::io::Result<TrainReport> {
    // v0.6.1: last-good backup before any training, and fast_learn
    // ON during training. Without fast_learn, every chunk ran
    // prediction-error candidates() = full edge scans, so cost grew
    // quadratically with associations — CPU melt, mutex held the
    // whole time, Android killed libqq.so. This was the crash.
    let _ = store.backup_last_good();
    let prev_fast_learn = brain.fast_learn;
    brain.fast_learn = true;
    let started = Instant::now();
    let start_associations = brain.association_count();
    let start_chunks = brain.nodes.len();
    let mut progress = TrainProgress {
        source: source.to_string(),
        bytes_total,
        bytes_done: start_offset,
        running: true,
        ..Default::default()
    };
    let mut pruned_during = 0usize;
    // Byte offset she has actually learned through (checkpoint
    // granularity is per-sentence, not per-block: stopping mid-block
    // must not skip unlearned sentences on resume).
    let mut checkpoint_offset = start_offset;
    let mut carry = String::new();
    let mut prev_sentence_chunks: Vec<String> = Vec::new();
    let mut block = [0u8; 8192];
    let mut stop_reason = "completed".to_string();
    let _ = std::fs::remove_file(cancel_path(store));
    write_heartbeat(store, &progress);

    'outer: loop {
        // Watchdog checks before each block.
        if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false)
            || cancel_path(store).exists()
        {
            stop_reason = "user-cancel: her person asked training to stop".to_string();
            break;
        }
        if limits.max_seconds > 0 && started.elapsed().as_secs() >= limits.max_seconds {
            stop_reason = format!(
                "limit-time: hit max training seconds ({}) — she stopped herself instead of suffering",
                limits.max_seconds
            );
            break;
        }
        if limits.max_rss_mb > 0 {
            if let Some(rss) = rss_mb() {
                if rss > limits.max_rss_mb {
                    stop_reason = format!(
                        "limit-rss: memory {rss} MB over cap {} MB — stopped to protect the device",
                        limits.max_rss_mb
                    );
                    break;
                }
            }
        }

        let n = match reader.read(&mut block) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                stop_reason = format!("error: read failed: {e}");
                break;
            }
        };
        let block_start = progress.bytes_done;
        progress.bytes_done += n as u64;
        let mut consumed_in_block: u64 = 0;
        let text = String::from_utf8_lossy(&block[..n]).to_string();
        let mut sentences = Vec::new();
        split_sentences(&text, &mut carry, &mut sentences);

        let sentence_chunks = parallel_chunk_sentences(&sentences, limits.threads);
        for (sentence, mut chunks) in sentences.into_iter().zip(sentence_chunks) {
            chunks.truncate(512); // one monster line can't blow her up
            if chunks.is_empty() {
                continue;
            }
            // v0.6: one-word dialogue lines ("Hi.") are real lessons,
            // and consecutive sentences are conversational turns:
            // prev sentence -> this sentence is how greetings learn
            // their replies. Previously both were discarded, so
            // trained greetings had no outgoing links and echoed.
            if chunks.len() == 1 {
                brain.learn_with_source(&chunks, "train");
                progress.chunks_learned += 1;
            } else {
                // Overlapping windows keep boundary transitions.
                let mut start = 0;
                while start < chunks.len() {
                    let end = (start + 24).min(chunks.len());
                    if end - start >= 2 {
                        brain.learn_with_source(&chunks[start..end], "train");
                    }
                    if end == chunks.len() { break; }
                    start = end - 2;
                }
                progress.chunks_learned += chunks.len();
            }
            if !prev_sentence_chunks.is_empty() {
                brain.learn_turn(&prev_sentence_chunks, &chunks, "turn:train");
            }
            prev_sentence_chunks = chunks.clone();
            progress.sentences += 1;
            consumed_in_block += sentence.len() as u64 + 1;
            checkpoint_offset = (block_start + consumed_in_block).min(progress.bytes_done);
            progress.new_associations =
                brain.association_count().saturating_sub(start_associations);
            progress.new_chunks = brain.nodes.len().saturating_sub(start_chunks);
            progress.elapsed_secs = started.elapsed().as_secs_f64();

            if limits.max_new_chunks > 0 && progress.new_chunks >= limits.max_new_chunks {
                stop_reason = format!(
                    "limit-chunks: grew {} new chunks (cap {}) — checkpointed, let her sleep/digest before more",
                    progress.new_chunks, limits.max_new_chunks
                );
                break 'outer;
            }
            if limits.max_chunks_learned > 0
                && progress.chunks_learned >= limits.max_chunks_learned
            {
                stop_reason = format!(
                    "limit-learned: learned {} chunks this run (cap {}) — checkpointed, she needs rest",
                    progress.chunks_learned, limits.max_chunks_learned
                );
                break 'outer;
            }
            // Watchdog + yield slice every 20 sentences: RSS/time/
            // cancel checked inside blocks too, and the server/OS
            // gets breathing room so she stays responsive.
            if progress.sentences % 20 == 0 {
                if limits.max_rss_mb > 0 {
                    if let Some(rss) = rss_mb() {
                        if rss > limits.max_rss_mb {
                            stop_reason = format!(
                                "limit-rss: memory {rss} MB over cap {} MB — stopped before Android could kill her",
                                limits.max_rss_mb
                            );
                            break 'outer;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }

            if limits.max_new_associations > 0
                && progress.new_associations >= limits.max_new_associations
            {
                stop_reason = format!(
                    "limit-associations: grew {} new associations (cap {}) — checkpointed so she can continue later without bloat",
                    progress.new_associations, limits.max_new_associations
                );
                break 'outer;
            }
            if limits.max_seconds > 0 && started.elapsed().as_secs() >= limits.max_seconds {
                stop_reason = format!(
                    "limit-time: hit max training seconds ({}) — she stopped herself instead of suffering",
                    limits.max_seconds
                );
                break 'outer;
            }
            if cancel.map(|c| c.load(Ordering::SeqCst)).unwrap_or(false)
                || cancel_path(store).exists()
            {
                stop_reason = "user-cancel: her person asked training to stop".to_string();
                break 'outer;
            }

            // Throttle: pace chunks/sec so the device stays usable.
            if limits.max_chunks_per_sec > 0 {
                let target = progress.chunks_learned as f64 / limits.max_chunks_per_sec as f64;
                let elapsed = started.elapsed().as_secs_f64();
                if target > elapsed {
                    std::thread::sleep(Duration::from_secs_f64((target - elapsed).min(1.0)));
                }
            }

            if progress.sentences % limits.checkpoint_every_sentences.max(1) == 0 {
                // Decay/prune during training so she doesn't suffer.
                pruned_during += brain.prune_weak(0.05);
                checkpoint(
                    store,
                    brain,
                    source_id,
                    checkpoint_offset,
                    progress.sentences,
                    progress.chunks_learned,
                )?;
                write_heartbeat(store, &progress);
                on_progress(&progress);
            }
        }
        progress.elapsed_secs = started.elapsed().as_secs_f64();
        on_progress(&progress);
    }

    // Flush trailing partial sentence on clean completion.
    if stop_reason == "completed" && !carry.trim().is_empty() {
        let chunks = chunk(carry.trim());
        if !chunks.is_empty() {
            brain.learn_with_source(&chunks, "train");
            if !prev_sentence_chunks.is_empty() {
                brain.learn_turn(&prev_sentence_chunks, &chunks, "turn:train");
            }
            progress.chunks_learned += chunks.len();
            progress.sentences += 1;
        }
    }

    progress.running = false;
    progress.stop_reason = stop_reason;
    progress.elapsed_secs = started.elapsed().as_secs_f64();
    progress.new_associations = brain.association_count().saturating_sub(start_associations);
    progress.new_chunks = brain.nodes.len().saturating_sub(start_chunks);
    brain.fast_learn = prev_fast_learn;
    pruned_during += brain.prune_weak(0.05);
    if progress.stop_reason == "completed" {
        checkpoint_offset = progress.bytes_done;
    }
    checkpoint(
        store,
        brain,
        source_id,
        checkpoint_offset,
        progress.sentences,
        progress.chunks_learned,
    )?;
    write_heartbeat(store, &progress);
    let report = TrainReport {
        checkpoint_bytes: checkpoint_offset,
        resumed_from_bytes: start_offset,
        pruned_during,
        rss_mb: rss_mb(),
        progress,
    };
    std::fs::write(report_path(store), report.to_text())?;
    let _ = std::fs::remove_file(cancel_path(store));
    on_progress(&report.progress);
    Ok(report)
}

/// Train from a file, streaming. With `resume`, seeks to her saved
/// checkpoint when it matches this file (path + size identity).
pub fn train_file(
    store: &Store,
    brain: &mut Brain,
    path: &Path,
    resume: bool,
    limits: &TrainLimits,
    cancel: Option<&AtomicBool>,
    on_progress: impl FnMut(&TrainProgress),
) -> std::io::Result<TrainReport> {
    let meta = std::fs::metadata(path)?;
    let total = meta.len();
    let source_id = format!("file:{}:{}", path.display(), total);
    let mut start_offset = 0u64;
    if resume {
        if let Some((saved_id, offset)) = saved_checkpoint(brain) {
            if saved_id == source_id && offset < total {
                start_offset = offset;
            }
        }
    }
    let mut file = std::fs::File::open(path)?;
    if start_offset > 0 {
        file.seek(SeekFrom::Start(start_offset))?;
    }
    train_reader(
        store,
        brain,
        file,
        &path.display().to_string(),
        &source_id,
        Some(total),
        start_offset,
        limits,
        cancel,
        on_progress,
    )
}

/// Train from pasted/uploaded text (serve GUI). The body is already
/// in memory (HTTP-capped); learning still streams sentence-wise
/// with the same watchdog/checkpoint/report.
pub fn train_text(
    store: &Store,
    brain: &mut Brain,
    text: &str,
    limits: &TrainLimits,
    cancel: Option<&AtomicBool>,
    on_progress: impl FnMut(&TrainProgress),
) -> std::io::Result<TrainReport> {
    let total = text.len() as u64;
    train_reader(
        store,
        brain,
        std::io::Cursor::new(text.as_bytes().to_vec()),
        "pasted-text",
        &format!("paste:{total}:{}", now_unix()),
        Some(total),
        0,
        limits,
        cancel,
        on_progress,
    )
}

/// `qq train --status`: last report + heartbeat freshness. A stale
/// heartbeat with an unfinished checkpoint means she was killed or
/// the device locked up — say why, offer resume.
pub fn train_status(store: &Store, brain: &Brain) -> String {
    let mut out = String::new();
    let heartbeat = std::fs::read_to_string(heartbeat_path(store)).unwrap_or_default();
    let hb_unix = heartbeat
        .lines()
        .find_map(|l| l.strip_prefix("unix="))
        .and_then(|v| v.parse::<u64>().ok());
    let hb_running = heartbeat.contains("running=true");
    if let Some(unix) = hb_unix {
        let age = now_unix().saturating_sub(unix);
        out.push_str(&format!(
            "heartbeat: {}s old{}\n",
            age,
            if hb_running { " (was running)" } else { "" }
        ));
        if hb_running && age > 120 {
            out.push_str(
                "why: heartbeat is stale — training was killed or the device locked up. Her memory is safe at the last checkpoint; resume continues from there.\n",
            );
        }
    } else {
        out.push_str("heartbeat: none yet\n");
    }
    if let Some((source_id, offset)) = saved_checkpoint(brain) {
        out.push_str(&format!("checkpoint: {source_id} at byte {offset}\n"));
        out.push_str("resume: qq train <same file> --resume\n");
    }
    match std::fs::read_to_string(report_path(store)) {
        Ok(report) => {
            out.push_str("last report:\n");
            for line in report.lines() {
                out.push_str(&format!("  {line}\n"));
            }
        }
        Err(_) => out.push_str("last report: none — she hasn't trained yet\n"),
    }
    out
}

/// Read stdin line-block-wise for `qq train -` (streaming, bounded).
pub fn train_stdin(
    store: &Store,
    brain: &mut Brain,
    limits: &TrainLimits,
    cancel: Option<&AtomicBool>,
    on_progress: impl FnMut(&TrainProgress),
) -> std::io::Result<TrainReport> {
    let stdin = std::io::stdin();
    let reader = stdin.lock();
    train_reader(
        store,
        brain,
        reader,
        "stdin",
        &format!("stdin:{}", now_unix()),
        None,
        0,
        limits,
        cancel,
        on_progress,
    )
}


// ---- Option C: train alongside (native + open-weight together) ----

/// Staged growth ladder from the plan: 600k -> ... -> 600M -> 1B.
/// A stage is only chosen when its f32 weight footprint fits the
/// 40%-of-RAM budget; bigger stages are named, never faked.
pub const GROWTH_STAGES: &[u64] = &[
    600_000, 2_000_000, 6_000_000, 20_000_000, 60_000_000,
    200_000_000, 600_000_000, 1_000_000_000,
];

#[derive(Debug, Clone)]
#[allow(dead_code)] // fields reported via CLI/dashboard JSON
pub struct GrowthPlan {
    pub total_ram_mb: Option<u64>,
    pub budget_mb: Option<u64>, // 40% of total
    pub chosen_stage_params: u64,
    pub next_stage_params: Option<u64>,
    pub note: String,
}

pub fn growth_plan() -> GrowthPlan {
    let total = crate::agent::total_ram_mb();
    let budget = crate::agent::ram_budget_mb(40);
    let chosen = match budget {
        Some(budget_mb) => GROWTH_STAGES.iter().copied()
            .filter(|params| params * 4 / (1024 * 1024) <= budget_mb)
            .last().unwrap_or(GROWTH_STAGES[0]),
        None => GROWTH_STAGES[0],
    };
    let next = GROWTH_STAGES.iter().copied().find(|p| *p > chosen);
    GrowthPlan {
        total_ram_mb: total,
        budget_mb: budget,
        chosen_stage_params: chosen,
        next_stage_params: next,
        note: match (total, budget) {
            (Some(t), Some(b)) => format!(
                "40% of {t} MB RAM = {b} MB budget; stage {chosen} params fits as f32, {}",
                next.map(|n| format!("next stage {n} needs {} MB and waits for more RAM",
                    n * 4 / (1024 * 1024))).unwrap_or_else(|| "top stage reached".into())),
            _ => "total RAM unknown on this OS — staying at the 600k stage, not guessing".into(),
        },
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct AlongsideReport {
    pub epochs: usize,
    pub native_sentences: usize,
    pub native_chunks: usize,
    pub model_name: String,
    pub adapter_loss_before: Option<f32>,
    pub adapter_loss_after: Option<f32>,
    pub model_note: String,
    pub growth: GrowthPlan,
    pub stop_reason: String,
}

/// Option C training: each epoch trains her native brain on the
/// text AND (when a model is selected) trains the alongside
/// model's bias adapter on user:/qumi: pairs in the same text, or
/// on sentence continuations when there are no pairs. The 40% RAM
/// guard cancels before starting when RSS already exceeds budget.
/// Adapter training is real gradient descent; base GGUF weights
/// are frozen (honest scope, see model::train_bias_adapter).
pub fn train_alongside(
    store: &Store,
    brain: &mut Brain,
    text: &str,
    epochs: usize,
    limits: &TrainLimits,
) -> Result<AlongsideReport, String> {
    let growth = growth_plan();
    if crate::agent::over_ram_budget(40) == Some(true) {
        return Ok(AlongsideReport {
            epochs: 0,
            native_sentences: 0,
            native_chunks: 0,
            model_name: String::new(),
            adapter_loss_before: None,
            adapter_loss_after: None,
            model_note: String::new(),
            growth,
            stop_reason: "cancelled-ram: RSS already over 40% of total RAM (40% rule)".into(),
        });
    }
    let epochs = epochs.clamp(1, 20);
    let mut sentences = 0;
    let mut chunks = 0;
    let mut stop_reason = "completed".to_string();
    for _ in 0..epochs {
        let mut progress = |_p: &TrainProgress| {};
        let report = train_text(store, brain, text, limits, None, &mut progress)
            .map_err(|e| e.to_string())?;
        sentences += report.progress.sentences;
        chunks += report.progress.chunks_learned;
        if report.progress.stop_reason != "completed" {
            stop_reason = report.progress.stop_reason.clone();
            break;
        }
        if crate::agent::over_ram_budget(40) == Some(true) {
            stop_reason = "cancelled-ram: crossed 40% of total RAM mid-training".into();
            break;
        }
    }
    // Alongside adapter: pairs if present, else first-half ->
    // second-half sentence continuations.
    let (model_name, loss_before, loss_after, model_note) =
        match crate::config::selected_model(store) {
            None => (String::new(), None, None,
                "no alongside model selected — native trained alone (qq config model <name>)".to_string()),
            Some(name) => {
                let pairs = crate::agent::parse_pairs(text);
                let pairs: Vec<(String, String)> = if !pairs.is_empty() {
                    pairs
                } else {
                    crate::scrape::sentences(text).into_iter().take(24)
                        .filter_map(|sentence| {
                            let words: Vec<&str> = sentence.split_whitespace().collect();
                            if words.len() < 4 { return None; }
                            let mid = words.len() / 2;
                            Some((words[..mid].join(" "), words[mid..].join(" ")))
                        }).collect()
                };
                match train_adapter_for_selected(store, &name, &pairs, epochs) {
                    Ok((before, after)) => (name, Some(before), Some(after),
                        "bias adapter trained (base weights frozen), saved beside the model".into()),
                    Err(e) => (name, None, None, format!("adapter not trained: {e}")),
                }
            }
        };
    Ok(AlongsideReport {
        epochs,
        native_sentences: sentences,
        native_chunks: chunks,
        model_name,
        adapter_loss_before: loss_before,
        adapter_loss_after: loss_after,
        model_note,
        growth,
        stop_reason,
    })
}

fn train_adapter_for_selected(
    store: &Store,
    name: &str,
    pairs: &[(String, String)],
    epochs: usize,
) -> Result<(f32, f32), String> {
    let path = crate::model::model_file_path(store, name)
        .ok_or_else(|| format!("selected model {name:?} file missing"))?;
    if path.to_string_lossy().ends_with(".quChunk") {
        return Err("model is chunk-compressed; decompress before adapter training".into());
    }
    let llama = crate::model::TinyLlama::load(&path)?;
    let bias = crate::model::load_adapter_bias(store, name);
    let (before, after, bias) =
        llama.train_bias_adapter(pairs, epochs * 10, 0.3, bias)?;
    crate::model::save_adapter_bias(store, name, &bias)?;
    Ok((before, after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::chunk as chunk_text;

    fn temp_store(tag: &str) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("qumi-train-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        (store, dir)
    }

    fn big_text(sentences: usize) -> String {
        let mut text = String::new();
        for i in 0..sentences {
            text.push_str(&format!(
                "the cat sleeps warm today. apple is red and sweet. the dog runs fast number{}. ",
                i % 50
            ));
        }
        text
    }

    #[test]
    fn trains_huge_text_chunked_with_progress_and_recall() {
        let (store, dir) = temp_store("huge");
        let mut brain = store.load().unwrap();
        let text = big_text(2000); // ~200KB
        assert!(text.len() > 150_000);
        let file = dir.join("big.txt");
        std::fs::write(&file, &text).unwrap();

        let mut progress_calls = 0;
        let report = train_file(
            &store,
            &mut brain,
            &file,
            false,
            &TrainLimits::default(),
            None,
            |_| progress_calls += 1,
        )
        .unwrap();
        assert_eq!(report.progress.stop_reason, "completed");
        assert!(report.progress.sentences > 1000, "{:?}", report.progress);
        assert!(progress_calls > 1, "progress must stream");
        assert_eq!(report.checkpoint_bytes, text.len() as u64);

        let mut reborn = store.load().unwrap();
        let out = reborn.generate(&chunk_text("the cat"), 6, |_| {});
        assert!(!out.is_empty(), "{out:?}");
        let out = reborn.generate(&chunk_text("apple is"), 4, |_| {});
        assert!(
            out.iter().any(|t| t.contains("red")),
            "recall red-ish completion: {out:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn watchdog_limit_stops_and_says_why_then_resumes() {
        let (store, dir) = temp_store("watchdog");
        let mut brain = store.load().unwrap();
        let text = big_text(2000);
        let file = dir.join("big.txt");
        std::fs::write(&file, &text).unwrap();

        // Tiny association cap simulates suffering/lockup guard.
        let limits = TrainLimits {
            max_new_associations: 30,
            checkpoint_every_sentences: 10,
            ..Default::default()
        };
        let report = train_file(&store, &mut brain, &file, false, &limits, None, |_| {}).unwrap();
        assert!(
            report.progress.stop_reason.starts_with("limit-associations"),
            "{}",
            report.progress.stop_reason
        );
        assert!(report.checkpoint_bytes > 0);
        assert!(report.checkpoint_bytes < text.len() as u64);

        // Status says why + offers resume.
        let status = train_status(&store, &brain);
        assert!(status.contains("limit-associations"), "{status}");
        assert!(status.contains("--resume"), "{status}");

        // Resume with generous limits completes from checkpoint.
        let report2 = train_file(
            &store,
            &mut brain,
            &file,
            true,
            &TrainLimits::default(),
            None,
            |_| {},
        )
        .unwrap();
        assert_eq!(report2.progress.stop_reason, "completed");
        assert_eq!(report2.resumed_from_bytes, report.checkpoint_bytes);
        assert_eq!(report2.checkpoint_bytes, text.len() as u64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_flag_stops_cleanly_with_why() {
        let (store, dir) = temp_store("cancel");
        let mut brain = store.load().unwrap();
        let cancel = AtomicBool::new(true);
        let report = train_text(
            &store,
            &mut brain,
            &big_text(500),
            &TrainLimits::default(),
            Some(&cancel),
            |_| {},
        )
        .unwrap();
        assert!(report.progress.stop_reason.starts_with("user-cancel"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn several_large_varied_files_caps_stop_cleanly() {
        // Alyshia crash sim: several varied files back-to-back.
        // Session-style remaining budget must stop cleanly, memory
        // intact, recall works after restart.
        let (store, dir) = temp_store("severalfiels");
        let mut brain = store.load().unwrap();
        let mut remaining = TrainLimits {
            max_new_associations: 600,
            max_new_chunks: 400,
            max_chunks_learned: 20_000,
            checkpoint_every_sentences: 50,
            ..Default::default()
        };
        let mut stopped = String::new();
        for f in 0..5 {
            let mut text = String::new();
            for i in 0..800 {
                text.push_str(&format!(
                    "file{f} topic{} word{} thing{} grows{} bright{} today. ",
                    i % 97, i * 7 % 389, i * 13 % 521, i % 31, i % 17
                ));
            }
            text.push_str("the cat sleeps warm. apple is red sweet. ");
            let report = train_text(&store, &mut brain, &text, &remaining, None, |_| {}).unwrap();
            remaining.max_new_associations =
                remaining.max_new_associations.saturating_sub(report.progress.new_associations);
            remaining.max_new_chunks =
                remaining.max_new_chunks.saturating_sub(report.progress.new_chunks);
            remaining.max_chunks_learned =
                remaining.max_chunks_learned.saturating_sub(report.progress.chunks_learned);
            if report.progress.stop_reason.starts_with("limit-") {
                stopped = report.progress.stop_reason.clone();
                break;
            }
            if remaining.max_new_associations == 0 || remaining.max_new_chunks == 0 {
                stopped = "limit-session simulated".into();
                break;
            }
        }
        assert!(stopped.starts_with("limit-"), "caps must stop: {stopped}");
        // Last-good backup exists from before training.
        assert!(store.dir.join("last-good/.quPhonics").exists());
        let mut reborn = store.load().unwrap();
        let out = reborn.generate(&chunk_text("the cat"), 4, |_| {});
        assert!(!out.is_empty(), "recall after caps: {out:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_heartbeat_status_says_killed_or_locked_up() {
        let (store, dir) = temp_store("stale");
        let brain = store.load().unwrap();
        std::fs::write(
            heartbeat_path(&store),
            format!("unix={}\nrunning=true\n", now_unix().saturating_sub(3600)),
        )
        .unwrap();
        let status = train_status(&store, &brain);
        assert!(status.contains("stale"), "{status}");
        assert!(status.contains("locked up"), "{status}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn time_limit_stops_and_reports() {
        let (store, dir) = temp_store("timelimit");
        let mut brain = store.load().unwrap();
        // Throttle hard + 1s cap: watchdog must stop her, with why.
        let limits = TrainLimits {
            max_seconds: 1,
            max_chunks_per_sec: 20,
            ..Default::default()
        };
        let report = train_text(&store, &mut brain, &big_text(2000), &limits, None, |_| {}).unwrap();
        assert!(
            report.progress.stop_reason.starts_with("limit-time"),
            "{}",
            report.progress.stop_reason
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn parallel_chunking_matches_sequential_and_uses_threads() {
        let sentences: Vec<String> = (0..64)
            .map(|i| format!("the cat{i} sleeps warm today number{i}"))
            .collect();
        let one = parallel_chunk_sentences(&sentences, 1);
        let many = parallel_chunk_sentences(&sentences, 8);
        assert_eq!(one, many, "order + content identical at any thread count");
        assert_eq!(many.len(), 64);
        let mut limits = TrainLimits::default();
        limits.threads = 64;
        assert!(limits.phone_safe().threads <= 16);
    }

    #[test]
    fn hf_dataset_text_extraction_jsonl_pairs_and_text() {
        let jsonl = "{\"instruction\":\"what color is the sky\",\"output\":\"sky is blue\"}\n\
                     {\"text\":\"the cat sleeps warm\"}\n";
        let (text, is_pairs) = dataset_text_to_trainable(jsonl, "train.jsonl");
        assert!(is_pairs);
        assert!(text.contains("user: what color is the sky"), "{text}");
        assert!(text.contains("qumi: sky is blue"), "{text}");

        let (text, is_pairs) =
            dataset_text_to_trainable("{\"text\":\"apple is red\\nsweet\"}\n", "data.jsonl");
        assert!(!is_pairs);
        assert!(text.contains("apple is red"), "{text}");

        let (text, _) = dataset_text_to_trainable("a,b\nhello,world\n", "data.csv");
        assert!(text.contains("hello world"), "{text}");
        let (text, is_pairs) = dataset_text_to_trainable("plain text here", "notes.txt");
        assert_eq!(text, "plain text here");
        assert!(!is_pairs);
    }


    #[test]
    fn growth_plan_respects_ram_budget() {
        let plan = growth_plan();
        assert!(GROWTH_STAGES.contains(&plan.chosen_stage_params));
        if let Some(budget) = plan.budget_mb {
            assert!(plan.chosen_stage_params * 4 / (1024 * 1024) <= budget
                || plan.chosen_stage_params == GROWTH_STAGES[0]);
        }
        assert!(!plan.note.is_empty());
    }

    #[test]
    fn train_alongside_native_epochs_without_model() {
        let dir = std::env::temp_dir().join(format!("qumi-alongside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        crate::agent::ensure_agent_layout(&store).unwrap();
        let mut brain = store.load().unwrap();
        let limits = TrainLimits::default();
        let report = train_alongside(&store, &mut brain,
            "the cat sleeps warm today. the dog runs fast outside.", 2, &limits).unwrap();
        assert_eq!(report.epochs, 2);
        assert!(report.native_chunks > 0, "{report:?}");
        assert!(report.model_note.contains("no alongside model"), "{report:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

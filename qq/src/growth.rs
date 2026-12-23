//! Growth v0.4: evaluation harness, repo learning, ask-tool.
//!
//! `qq eval` tests her like a kid — vocabulary, recall, sequence
//! completion, self-correction, 2-hop reasoning — against a SANDBOX
//! COPY of her brain. Her real memory is never polluted by the test;
//! only the score history lands in `.quThink` (eval log), so her
//! growth chart is hers to keep.

use crate::brain::Brain;
use crate::chunker::chunk;
use crate::store::Store;

#[derive(Debug, Clone, PartialEq)]
pub struct EvalReport {
    pub unix: u64,
    pub vocabulary: f32,
    pub recall: f32,
    pub sequence: f32,
    pub correction: f32,
    pub two_hop: f32,
    pub overall: f32,
}

impl EvalReport {
    pub fn line(&self) -> String {
        format!(
            "{} vocab={:.2} recall={:.2} sequence={:.2} correction={:.2} two_hop={:.2} overall={:.2}",
            self.unix, self.vocabulary, self.recall, self.sequence, self.correction,
            self.two_hop, self.overall
        )
    }
    pub fn bars(&self) -> String {
        fn bar(label: &str, v: f32) -> String {
            let filled = (v.clamp(0.0, 1.0) * 20.0).round() as usize;
            format!(
                "  {label:<11} [{}{}] {:.2}",
                "█".repeat(filled),
                "░".repeat(20 - filled),
                v
            )
        }
        [
            bar("vocabulary", self.vocabulary),
            bar("recall", self.recall),
            bar("sequence", self.sequence),
            bar("correction", self.correction),
            bar("two-hop", self.two_hop),
            bar("overall", self.overall),
        ]
        .join("\n")
    }
}

/// Run growth tests on a sandbox copy; record only the score line in
/// her real eval log. Returns the report.
pub fn run_eval(brain: &mut Brain) -> EvalReport {
    let now = crate::life::now_unix();
    // Vocabulary: chunks known beyond seed, soft-capped.
    let vocab = brain
        .nodes
        .keys()
        .filter(|n| !n.contains('+'))
        .count()
        .saturating_sub(crate::brain::SEED.len());
    let vocabulary = (vocab as f32 / 120.0).clamp(0.0, 1.0);

    // Recall: prompt with the first two chunks of recent episodes,
    // check she completes toward what she actually heard.
    let mut recall_hits = 0usize;
    let mut recall_total = 0usize;
    {
        let mut sandbox = brain.clone();
        let episodes: Vec<Vec<String>> = brain
            .episodes
            .iter()
            .rev()
            .filter(|e| e.chunks.len() >= 3)
            .take(12)
            .map(|e| e.chunks.clone())
            .collect();
        for ep in &episodes {
            let prompt = &ep[..2];
            let expected = &ep[2];
            let out = sandbox.generate(prompt, 3, |_| {});
            recall_total += 1;
            if out.iter().any(|t| t == expected || t.split('+').any(|p| p == expected)) {
                recall_hits += 1;
            }
        }
    }
    let recall = if recall_total == 0 {
        0.0
    } else {
        recall_hits as f32 / recall_total as f32
    };

    // Sequence + correction + 2-hop: taught only inside the sandbox.
    let (sequence, correction, two_hop) = {
        let mut sandbox = Brain::newborn(0xE7A1);
        for _ in 0..4 {
            sandbox.learn(&chunk("the cat sleeps"));
            sandbox.learn(&chunk("the dog runs"));
        }
        let a = sandbox.generate(&chunk("the cat"), 2, |_| {});
        let b = sandbox.generate(&chunk("the dog"), 2, |_| {});
        let sequence = ((a.first().map(|s| s.as_str()) == Some("sleeps")) as u8
            + (b.first().map(|s| s.as_str()) == Some("runs")) as u8) as f32
            / 2.0;

        for _ in 0..5 {
            sandbox.learn(&chunk("apple is red"));
        }
        for _ in 0..3 {
            sandbox.learn(&chunk("apple is blue"));
        }
        let out = sandbox.generate(&chunk("apple is"), 2, |_| {});
        let correction = if out.first().map(|s| s.as_str()) == Some("red") {
            1.0
        } else {
            0.0
        };

        for _ in 0..4 {
            sandbox.learn(&chunk("alpha beta"));
            sandbox.learn(&chunk("beta gamma"));
        }
        let out = sandbox.generate(&chunk("alpha"), 6, |_| {});
        let two_hop = if out.contains(&"gamma".to_string()) {
            1.0
        } else {
            0.0
        };
        (sequence, correction, two_hop)
    };

    let overall = (vocabulary + recall + sequence + correction + two_hop) / 5.0;
    let report = EvalReport {
        unix: now,
        vocabulary,
        recall,
        sequence,
        correction,
        two_hop,
        overall,
    };
    brain.eval_log.push(report.line());
    if brain.eval_log.len() > 100 {
        let excess = brain.eval_log.len() - 100;
        brain.eval_log.drain(..excess);
    }
    report
}

/// Growth chart from eval history (text bars, oldest -> newest overall).
pub fn growth_chart(brain: &Brain) -> String {
    if brain.eval_log.is_empty() {
        return "  no evals yet — run qq eval".to_string();
    }
    brain
        .eval_log
        .iter()
        .rev()
        .take(10)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|line| {
            let overall = line
                .split_whitespace()
                .find_map(|kv| kv.strip_prefix("overall="))
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(0.0);
            let filled = (overall.clamp(0.0, 1.0) * 20.0).round() as usize;
            format!(
                "  {} [{}{}] {:.2}",
                crate::store::format_date(
                    line.split_whitespace()
                        .next()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0)
                ),
                "█".repeat(filled),
                "░".repeat(20 - filled),
                overall
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------- Repo learning ----------

#[derive(Debug, Default)]
pub struct RepoReport {
    pub files: usize,
    pub lines: usize,
    pub chunks_learned: usize,
    pub skipped: usize,
    pub stop_reason: String,
}

const REPO_EXTS: &[&str] = &[
    "rs", "py", "js", "ts", "c", "h", "cpp", "hpp", "java", "kt", "sh", "toml", "go", "rb",
    "md", "txt",
];
const SKIP_DIRS: &[&str] = &[
    ".git", "target", "node_modules", ".hg", ".svn", "dist", "build", "__pycache__",
];

fn gitignore_patterns(root: &std::path::Path) -> Vec<String> {
    // .gitignore-ish basics: plain names/prefixes, no glob engine.
    let mut out = Vec::new();
    if let Ok(text) = std::fs::read_to_string(root.join(".gitignore")) {
        for line in text.lines() {
            let line = line.trim().trim_end_matches('/');
            if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
                continue;
            }
            out.push(line.trim_start_matches('/').to_string());
        }
    }
    out
}

fn collect_repo_files(
    root: &std::path::Path,
    dir: &std::path::Path,
    ignored: &[String],
    out: &mut Vec<std::path::PathBuf>,
    skipped: &mut usize,
    depth: usize,
) {
    if out.len() >= 300 || depth > 10 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for entry in paths {
        let name = entry
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let rel = entry
            .strip_prefix(root)
            .unwrap_or(&entry)
            .to_string_lossy()
            .to_string();
        if SKIP_DIRS.contains(&name.as_str())
            || ignored.iter().any(|p| rel == *p || rel.starts_with(&format!("{p}/")) || name == *p)
        {
            *skipped += 1;
            continue;
        }
        if entry.is_dir() {
            collect_repo_files(root, &entry, ignored, out, skipped, depth + 1);
        } else if entry
            .extension()
            .map(|e| REPO_EXTS.contains(&e.to_string_lossy().as_ref()))
            .unwrap_or(false)
        {
            out.push(entry);
        } else {
            *skipped += 1; // binaries and unknowns: she doesn't eat them
        }
        if out.len() >= 300 {
            return;
        }
    }
}

/// `qq learn-repo <local path>`: learn code+docs patterns from a local
/// repo directory with caps/watchdog, episodes source "repo".
/// Remote repo URLs go through scrape-internet limits (honest: no
/// git cloning in qq; her person clones, she reads).
pub fn learn_repo(
    brain: &mut Brain,
    path: &std::path::Path,
    limits: &crate::train::TrainLimits,
) -> std::io::Result<RepoReport> {
    if !path.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "learn-repo needs a local repo directory (got {}). For a remote repo: clone it first, or qq scrape-internet <url> within scrape limits.",
                path.display()
            ),
        ));
    }
    let ignored = gitignore_patterns(path);
    let mut files = Vec::new();
    let mut skipped = 0usize;
    collect_repo_files(path, path, &ignored, &mut files, &mut skipped, 0);

    let started = std::time::Instant::now();
    let start_assoc = brain.association_count();
    brain.fast_learn = true;
    let mut report = RepoReport {
        skipped,
        stop_reason: "completed".to_string(),
        ..Default::default()
    };
    let mut total_bytes = 0u64;
    'outer: for file in &files {
        let Ok(meta) = std::fs::metadata(file) else { continue };
        if meta.len() > 256 * 1024 {
            report.skipped += 1;
            continue;
        }
        total_bytes += meta.len();
        if total_bytes > 6 * 1024 * 1024 {
            report.stop_reason = "limit-bytes: 6MB repo cap reached".to_string();
            break;
        }
        let Ok(text) = std::fs::read_to_string(file) else {
            report.skipped += 1;
            continue;
        };
        let is_doc = file
            .extension()
            .map(|e| e == "md" || e == "txt")
            .unwrap_or(false);
        report.files += 1;
        for line in text.lines() {
            let chunks = if is_doc {
                chunk(line)
            } else {
                crate::senses::code_chunks(line)
            };
            if chunks.len() >= 2 {
                brain.learn_with_source(&chunks, "repo");
                report.chunks_learned += chunks.len();
                report.lines += 1;
            }
            if limits.max_new_associations > 0
                && brain.association_count().saturating_sub(start_assoc)
                    >= limits.max_new_associations
            {
                report.stop_reason = format!(
                    "limit-associations: grew {} (cap {})",
                    brain.association_count().saturating_sub(start_assoc),
                    limits.max_new_associations
                );
                break 'outer;
            }
            if limits.max_seconds > 0 && started.elapsed().as_secs() >= limits.max_seconds {
                report.stop_reason = format!("limit-time: {}s", limits.max_seconds);
                break 'outer;
            }
        }
    }
    brain.fast_learn = false;
    brain.prune_weak(0.05);
    Ok(report)
}

// ---------- Ask-tool (Buffy / ChatGPT contact slice) ----------

/// `qq ask-tool <name> "..."`: ask a registered tool (local command
/// or plain-HTTP endpoint) a question and learn from its answer.
/// Explicit mom invocation only. No fake integrations: Buffy/ChatGPT
/// contact is whatever command/endpoint her person registered;
/// credentials are never stored by qq.
pub fn ask_tool(
    store: &Store,
    brain: &mut Brain,
    name: &str,
    prompt: &str,
) -> std::io::Result<String> {
    let tool = crate::life::list_tools(store)
        .into_iter()
        .find(|t| t.name == name)
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!(
                    "no tool named {name:?} registered — qq tool register {name} command <program> (or http <url>) first"
                ),
            )
        })?;
    let (success, answer) = match tool.kind.as_str() {
        "command" => match std::process::Command::new(&tool.target).arg(prompt).output() {
            Ok(out) => (
                out.status.success(),
                String::from_utf8_lossy(&out.stdout).trim().to_string(),
            ),
            Err(e) => (false, format!("could not run: {e}")),
        },
        "http" => {
            // Plain HTTP endpoint; prompt appended as ?q= (encoded simply).
            let q: String = prompt
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_string()
                    } else if c == ' ' {
                        "+".to_string()
                    } else {
                        format!("%{:02X}", c as u32)
                    }
                })
                .collect();
            let sep = if tool.target.contains('?') { "&" } else { "?" };
            match crate::scrape::fetch(&format!("{}{sep}q={q}", tool.target)) {
                Ok(body) => (
                    true,
                    crate::scrape::html_to_text(&String::from_utf8_lossy(&body))
                        .trim()
                        .to_string(),
                ),
                Err(e) => (false, e),
            }
        }
        _ => (false, "unknown tool kind".to_string()),
    };
    let entry = brain.tool_outcomes.entry(name.to_string()).or_insert((0, 0));
    if success {
        entry.0 += 1;
    } else {
        entry.1 += 1;
    }
    let mut learned = 0usize;
    if success && !answer.is_empty() {
        // Learn from the answer like a conversation, capped.
        for sentence in crate::scrape::sentences(&answer).iter().take(20) {
            let chunks = chunk(sentence);
            learned += chunks.len();
            brain.learn_with_source(&chunks, &format!("tool:{name}"));
        }
        if learned == 0 {
            let chunks = chunk(&answer);
            learned = chunks.len();
            brain.learn_with_source(&chunks, &format!("tool:{name}"));
        }
    }
    Ok(format!(
        "asked {name}: {}\nanswer: {}\nlearned {learned} chunks from the answer (source tool:{name})",
        if success { "answered" } else { "failed honestly" },
        answer.chars().take(600).collect::<String>()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_store(tag: &str) -> (Store, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("qumi-growth-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        (store, dir)
    }

    #[test]
    fn eval_scores_and_never_pollutes_real_memory() {
        let (store, dir) = temp_store("eval");
        let mut brain = store.load().unwrap();
        for _ in 0..5 {
            brain.learn(&chunk("the cat sleeps"));
            brain.learn(&chunk("apple is red"));
        }
        let edges_before = brain.edges.clone();
        let transitions_before = brain.transitions.clone();
        let nodes_before = brain.nodes.len();
        let report = run_eval(&mut brain);
        assert!(report.sequence >= 0.99, "{report:?}");
        assert!(report.correction >= 0.99, "{report:?}");
        assert!(report.two_hop >= 0.99, "{report:?}");
        assert!(report.recall > 0.0, "{report:?}");
        assert!(report.overall > 0.3, "{report:?}");
        // Real memory untouched except the eval score line.
        assert_eq!(brain.edges, edges_before);
        assert_eq!(brain.transitions, transitions_before);
        assert_eq!(brain.nodes.len(), nodes_before);
        assert_eq!(brain.eval_log.len(), 1);
        assert!(growth_chart(&brain).contains("█") || growth_chart(&brain).contains("░"));
        store.save(&brain).unwrap();
        let reborn = store.load().unwrap();
        assert_eq!(reborn.eval_log.len(), 1, "eval history persists");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn learn_repo_skips_git_and_binaries() {
        let (store, dir) = temp_store("repo");
        let repo = dir.join("repo");
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join("src/main.rs"), "fn main() { println hello }\nfn main() { println hello }\n").unwrap();
        fs::write(repo.join("README.md"), "the cat sleeps warm today.\nthe cat sleeps warm today.\n").unwrap();
        fs::write(repo.join(".git/config"), "secret junk chunks here\n").unwrap();
        fs::write(repo.join("blob.bin"), [0u8, 159, 146, 150]).unwrap();
        fs::write(repo.join(".gitignore"), "ignored.rs\n").unwrap();
        fs::write(repo.join("ignored.rs"), "fn ignored() { nope nope }\n").unwrap();
        let mut brain = store.load().unwrap();
        let limits = crate::train::TrainLimits::default();
        let report = learn_repo(&mut brain, &repo, &limits).unwrap();
        assert!(report.files >= 2, "{report:?}");
        assert!(report.chunks_learned > 0, "{report:?}");
        assert!(report.skipped >= 2, "git/bin/ignored skipped: {report:?}");
        assert!(!brain.nodes.contains_key("secret"), "git internals not learned");
        assert!(brain.episodes.iter().any(|e| e.source == "repo"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ask_tool_learns_from_local_command_answer() {
        let (store, dir) = temp_store("ask");
        // Local echo fixture: a tiny shell script answering with a sentence.
        let script = dir.join("buffy-fixture.sh");
        fs::write(&script, "#!/bin/sh\necho \"the moon glows bright tonight.\"\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        }
        crate::life::register_tool(&store, "buffy", "command", script.to_str().unwrap()).unwrap();
        let mut brain = store.load().unwrap();
        let out = ask_tool(&store, &mut brain, "buffy", "what does the moon do").unwrap();
        assert!(out.contains("moon glows"), "{out}");
        assert!(
            brain.episodes.iter().any(|e| e.source == "tool:buffy"),
            "answer learned as tool episode"
        );
        let gen = brain.generate(&chunk("the moon"), 4, |_| {});
        assert!(gen.contains(&"glows".to_string()), "{gen:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}

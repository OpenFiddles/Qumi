//! Background file learning (v0.6), consent-first: only folders her
//! person explicitly granted (Android SAF limited access, or All
//! Files Access if mom chose it) are ever scanned. Sensitive names
//! are skipped even with all access. New/changed text-like files are
//! chunk-streamed through training caps; state remembers mtime+size
//! so unchanged files are not relearned.
use crate::brain::Brain;
use crate::chunker::chunk;
use crate::store::Store;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct LearnFilesReport {
    pub scanned: usize,
    pub learned_files: usize,
    pub skipped_sensitive: usize,
    pub skipped_unchanged: usize,
    pub chunks_learned: usize,
    pub stop_reason: String,
}

const TEXT_EXTS: &[&str] = &["txt","md","markdown","json","csv","log","rs","py","js","ts","html","css","toml","yaml","yml","xml","ini","sh","java","kt","c","h","cpp"];
const SENSITIVE: &[&str] = &["password","passwd","secret","credential","token","wallet","private","id_rsa",".env",".pem",".key","keystore","seed phrase","recovery"];

pub fn is_sensitive_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    SENSITIVE.iter().any(|s| n.contains(s))
}
pub fn is_text_like(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str())
        .map(|e| TEXT_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>, skipped_sensitive: &mut usize) {
    if depth > 8 || out.len() > 5000 { return; }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') && name != "." {
            if is_sensitive_name(&name) { *skipped_sensitive += 1; }
            continue; // hidden files/dirs never poked
        }
        if is_sensitive_name(&name) { *skipped_sensitive += 1; continue; }
        if path.is_dir() {
            if ["node_modules","target",".git","Android"].contains(&name.as_str()) && depth > 0 { continue; }
            collect(&path, depth + 1, out, skipped_sensitive);
        } else if is_text_like(&path) {
            out.push(path);
        }
    }
}

pub fn learn_files(store: &Store, brain: &mut Brain, dir: &Path, max_files: usize, max_bytes: u64) -> std::io::Result<LearnFilesReport> {
    let mut report = LearnFilesReport::default();
    // Device exhaustion guard: only device tiredness stops her.
    let p = crate::body::proprioception(store);
    crate::body::feel_body(&mut brain.body, &p);
    let state_path = store.dir.join("learn-files-state.txt");
    let mut state: HashMap<String, (u64, u64)> = HashMap::new();
    if let Ok(text) = std::fs::read_to_string(&state_path) {
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() == 3 {
                state.insert(parts[0].to_string(),
                    (parts[1].parse().unwrap_or(0), parts[2].parse().unwrap_or(0)));
            }
        }
    }
    let mut files = Vec::new();
    collect(dir, 0, &mut files, &mut report.skipped_sensitive);
    files.sort();
    let mut bytes_used: u64 = 0;
    for path in files {
        report.scanned += 1;
        if report.learned_files >= max_files {
            report.stop_reason = format!("cap: {max_files} files this run — rest next scan");
            break;
        }
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        let size = meta.len();
        if size == 0 || size > 2 * 1024 * 1024 { continue; }
        let mtime = meta.modified().ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs()).unwrap_or(0);
        let key = path.to_string_lossy().to_string();
        if state.get(&key) == Some(&(mtime, size)) {
            report.skipped_unchanged += 1;
            continue;
        }
        if bytes_used + size > max_bytes {
            report.stop_reason = format!("cap: {max_bytes} bytes this run — rest next scan");
            break;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        bytes_used += size;
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let source = format!("file:{name}");
        let mut prev: Vec<String> = Vec::new();
        for sentence in text.split(|c| matches!(c, '.' | '!' | '?' | '\n')) {
            let chunks = chunk(sentence);
            if chunks.is_empty() { continue; }
            brain.learn_with_source(&chunks, &source);
            if !prev.is_empty() { brain.learn_turn(&prev, &chunks, "turn:file"); }
            report.chunks_learned += chunks.len();
            prev = chunks;
        }
        state.insert(key, (mtime, size));
        report.learned_files += 1;
    }
    if report.stop_reason.is_empty() { report.stop_reason = "completed".into(); }
    let mut out = String::new();
    let mut rows: Vec<_> = state.iter().collect();
    rows.sort();
    for (k, (m, s)) in rows { out.push_str(&format!("{k}\t{m}\t{s}\n")); }
    std::fs::write(&state_path, out)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensitive_names_always_skipped() {
        for n in [".env", "my-passwords.txt", "wallet-backup.json", "id_rsa", "api_token.md"] {
            assert!(is_sensitive_name(n), "{n}");
        }
        assert!(!is_sensitive_name("notes.txt"));
    }
    #[test]
    fn learns_new_skips_unchanged_and_sensitive() {
        let dir = std::env::temp_dir().join(format!("qumi-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::write(dir.join("data/notes.txt"), "Hi. Hello friend. The cat sleeps warm.").unwrap();
        std::fs::write(dir.join("data/passwords.txt"), "secret stuff here.").unwrap();
        std::fs::write(dir.join("data/photo.png"), "not text").unwrap();
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        let r = learn_files(&store, &mut brain, &dir.join("data"), 20, 1_000_000).unwrap();
        assert_eq!(r.learned_files, 1, "{r:?}");
        assert!(r.skipped_sensitive >= 1);
        let out = brain.respond_to(&chunk("hi"), "serve");
        assert!(out.contains(&"hello".to_string()), "file dialogue recall: {out:?}");
        let r2 = learn_files(&store, &mut brain, &dir.join("data"), 20, 1_000_000).unwrap();
        assert_eq!(r2.learned_files, 0);
        assert_eq!(r2.skipped_unchanged, 1);
        let r3 = learn_files(&store, &mut brain, &dir.join("data"), 0, 1_000_000).unwrap();
        assert!(r3.stop_reason.starts_with("cap"), "{r3:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

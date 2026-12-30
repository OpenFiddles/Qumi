//! `qq backup`: copy her brain files and diary into one new dated
//! folder under a backup root.
//!
//! Read-only on her data: every source file is read and never written,
//! moved, trimmed or deleted. Older backups are never touched. A new
//! backup uses a new folder (`YYYY-MM-DD-HHMM` local time); if that
//! folder already exists, the command refuses instead of overwriting.
//!
//! Missing brain files or an unmakeable backup folder are honest
//! refusals (Err), never a partial "success" or an invented copy.

use crate::diary::diary_path;
use crate::store::{create_private_dir_all, format_date, Store};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Name of the default backup root, placed beside her data folder.
pub const BACKUP_DIR_NAME: &str = "backups";

#[derive(Debug)]
pub struct BackupReport {
    pub path: PathBuf,
    pub files: usize,
    pub bytes: u64,
}

impl BackupReport {
    /// Total size in KB (rounded up so a non-empty copy is never 0 KB).
    pub fn kb(&self) -> u64 {
        (self.bytes + 1023) / 1024
    }

    /// One plain line: where the copy went, how many files, total KB.
    pub fn line(&self) -> String {
        format!(
            "Backed up {} file{} ({} KB) to {}",
            self.files,
            if self.files == 1 { "" } else { "s" },
            self.kb(),
            self.path.display()
        )
    }
}

/// Default backup root: `backups/` beside the data folder
/// (e.g. `~/.qumi` -> `~/backups`).
pub fn default_backup_root(store: &Store) -> PathBuf {
    let parent = store
        .dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    parent.join(BACKUP_DIR_NAME)
}

/// Parse a numeric UTC offset like `+0530`, `-0700`, `+05:30` or `Z`
/// into seconds. Returns None for anything else (never guesses).
pub fn parse_utc_offset(text: &str) -> Option<i64> {
    let s = text.trim();
    if s == "Z" || s.eq_ignore_ascii_case("UTC") {
        return Some(0);
    }
    let sign = match s.as_bytes().first()? {
        b'+' => 1i64,
        b'-' => -1i64,
        _ => return None,
    };
    let rest = &s[1..];
    let digits: String = rest.chars().filter(|c| *c != ':').collect();
    if digits.len() != 4 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let hours: i64 = digits[0..2].parse().ok()?;
    let minutes: i64 = digits[2..4].parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3600 + minutes * 60))
}

/// Local UTC offset in seconds, asked from the system `date +%z`.
/// Falls back to UTC (0) when the system cannot say — never invents
/// an offset.
pub fn local_offset_seconds() -> i64 {
    match std::process::Command::new("date").arg("+%z").output() {
        Ok(out) if out.status.success() => {
            parse_utc_offset(&String::from_utf8_lossy(&out.stdout)).unwrap_or(0)
        }
        _ => 0,
    }
}

/// Dated folder name in local time: `YYYY-MM-DD-HHMM`.
pub fn stamp_from_unix(now_unix: u64, offset_secs: i64) -> String {
    let local = now_unix as i64 + offset_secs;
    let day_start = local.div_euclid(86400) * 86400;
    let date = format_date(day_start.max(0) as u64);
    let secs = local.rem_euclid(86400);
    format!("{date}-{:02}{:02}", secs / 3600, (secs % 3600) / 60)
}

fn write_private_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    f.write_all(bytes)
}

/// Copy the six brain files and `diary.txt` (when it exists) into
/// `<root>/<stamp>/`. Returns Err with an honest reason when brain
/// files are missing or the folder cannot be made. Sources are only
/// read; an existing folder or older backup is never touched.
pub fn run(store: &Store, root: &Path, stamp: &str) -> Result<BackupReport, String> {
    let mut missing: Vec<&str> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    for name in Store::CORE_FILES {
        let p = store.dir.join(name);
        if fs::metadata(&p).map(|m| m.is_file()).unwrap_or(false) {
            files.push(p);
        } else {
            missing.push(name);
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "brain files are missing: {} (run qq setup first)",
            missing.join(", ")
        ));
    }
    let diary = diary_path(store);
    if fs::metadata(&diary).map(|m| m.is_file()).unwrap_or(false) {
        files.push(diary);
    }

    create_private_dir_all(root).map_err(|e| {
        format!(
            "could not make backup folder {}: {e}",
            root.display()
        )
    })?;
    let target = root.join(stamp);
    if target.exists() {
        return Err(format!(
            "backup folder already exists: {} (not overwritten)",
            target.display()
        ));
    }
    create_private_dir_all(&target).map_err(|e| {
        format!(
            "could not make backup folder {}: {e}",
            target.display()
        )
    })?;

    let mut total: u64 = 0;
    let mut copied: usize = 0;
    for src in &files {
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "?".into());
        let bytes = match fs::read(src) {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::remove_dir_all(&target);
                return Err(format!("could not read {}: {e}", src.display()));
            }
        };
        if let Err(e) = write_private_bytes(&target.join(&name), &bytes) {
            let _ = fs::remove_dir_all(&target);
            return Err(format!("could not write backup copy of {name}: {e}"));
        }
        total += bytes.len() as u64;
        copied += 1;
    }
    Ok(BackupReport {
        path: target,
        files: copied,
        bytes: total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qumi-backup-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn born_store(tag: &str) -> (Store, PathBuf) {
        let root = temp_root(tag);
        let store = Store::new(root.join("home").join(".qumi"));
        store.setup().unwrap();
        fs::write(store.dir.join("diary.txt"), "--- 2026-12-30\n[facts] test diary\n").unwrap();
        (store, root)
    }

    fn snapshot(store: &Store) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        for name in Store::CORE_FILES {
            out.push((
                name.to_string(),
                fs::read(store.dir.join(name)).unwrap(),
            ));
        }
        out.push((
            "diary.txt".to_string(),
            fs::read(store.dir.join("diary.txt")).unwrap(),
        ));
        out
    }

    #[test]
    fn stamp_is_local_date_and_hhmm() {
        // 2026-12-30 14:30 UTC
        let t = 1_798_641_000;
        assert_eq!(stamp_from_unix(t, 0), "2026-12-30-1430");
        assert_eq!(stamp_from_unix(t, -5 * 3600), "2026-12-30-0930");
        assert_eq!(stamp_from_unix(t, 5 * 3600 + 30 * 60), "2026-12-30-2000");
        assert_eq!(stamp_from_unix(t, 10 * 3600), "2026-12-31-0030");
        assert_eq!(stamp_from_unix(0, 0), "1970-01-01-0000");
    }

    #[test]
    fn utc_offset_parsing_is_strict() {
        assert_eq!(parse_utc_offset("+0530"), Some(5 * 3600 + 30 * 60));
        assert_eq!(parse_utc_offset("-0700"), Some(-7 * 3600));
        assert_eq!(parse_utc_offset("+05:30"), Some(5 * 3600 + 30 * 60));
        assert_eq!(parse_utc_offset("Z"), Some(0));
        assert_eq!(parse_utc_offset("garbage"), None);
        assert_eq!(parse_utc_offset("+2500"), None);
        assert_eq!(parse_utc_offset(""), None);
    }

    #[test]
    fn default_root_is_beside_her_data_folder() {
        let root = temp_root("default-root");
        let store = Store::new(root.join("home").join(".qumi"));
        assert_eq!(
            default_backup_root(&store),
            root.join("home").join("backups")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_copies_real_files_exactly_and_leaves_source_unchanged() {
        let (store, root) = born_store("copy");
        let before = snapshot(&store);
        let backups = root.join("home").join("backups");
        let report = run(&store, &backups, "2026-12-30-1430").unwrap();

        assert_eq!(report.path, backups.join("2026-12-30-1430"));
        assert_eq!(report.files, 7);
        assert!(report.bytes > 0);
        assert_eq!(report.kb(), (report.bytes + 1023) / 1024);
        let line = report.line();
        assert!(line.contains("7 files"), "{line}");
        assert!(line.contains(&format!("{} KB", report.kb())), "{line}");
        assert!(line.contains(&report.path.display().to_string()), "{line}");

        // Every copied file matches its source byte for byte.
        for (name, src_bytes) in &before {
            let copied = fs::read(report.path.join(name)).unwrap();
            assert_eq!(&copied, src_bytes, "copied {name} differs from source");
        }
        assert!(report.path.join("diary.txt").is_file());

        // Her source files are unchanged.
        for (name, src_bytes) in &before {
            assert_eq!(
                &fs::read(store.dir.join(name)).unwrap(),
                src_bytes,
                "source {name} changed"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_never_touches_older_backups_and_refuses_same_name() {
        let (store, root) = born_store("older");
        let backups = root.join("home").join("backups");
        let older = backups.join("2026-12-29-1000");
        fs::create_dir_all(&older).unwrap();
        fs::write(older.join("keep.txt"), "older backup stays").unwrap();

        let first = run(&store, &backups, "2026-12-30-1430").unwrap();
        assert!(first.path.is_dir());
        assert_eq!(
            fs::read_to_string(older.join("keep.txt")).unwrap(),
            "older backup stays"
        );
        assert_eq!(fs::read_dir(&older).unwrap().count(), 1);

        let before = snapshot(&store);
        let err = run(&store, &backups, "2026-12-30-1430").unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(fs::read_to_string(older.join("keep.txt")).unwrap(), "older backup stays");
        for (name, src_bytes) in &before {
            assert_eq!(&fs::read(store.dir.join(name)).unwrap(), src_bytes, "{name}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_brain_files_are_refused_without_making_a_folder() {
        let root = temp_root("missing");
        let store = Store::new(root.join("home").join(".qumi"));
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.dir.join(".qumi"), "name=Qumi\n").unwrap();
        let backups = root.join("home").join("backups");
        let err = run(&store, &backups, "2026-12-30-1430").unwrap_err();
        assert!(err.contains("brain files are missing"), "{err}");
        assert!(err.contains(".quPhonics"), "{err}");
        assert!(!backups.exists(), "no backup root on refusal");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unmakeable_backup_folder_is_refused_and_sources_stay_same() {
        let (store, root) = born_store("unmakeable");
        let before = snapshot(&store);
        // A plain file where the backup root must be makes mkdir fail.
        let blocker = root.join("home").join("backups");
        fs::write(&blocker, "not a folder").unwrap();
        let err = run(&store, &blocker, "2026-12-30-1430").unwrap_err();
        assert!(err.contains("could not make backup folder"), "{err}");
        assert_eq!(fs::read_to_string(&blocker).unwrap(), "not a folder");
        for (name, src_bytes) in &before {
            assert_eq!(&fs::read(store.dir.join(name)).unwrap(), src_bytes, "{name}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_without_diary_still_copies_brain_files() {
        let root = temp_root("nodiary");
        let store = Store::new(root.join("home").join(".qumi"));
        store.setup().unwrap();
        let before: Vec<Vec<u8>> = Store::CORE_FILES
            .iter()
            .map(|n| fs::read(store.dir.join(n)).unwrap())
            .collect();
        let backups = root.join("home").join("backups");
        let report = run(&store, &backups, "2026-12-30-1430").unwrap();
        assert_eq!(report.files, 6);
        assert!(!report.path.join("diary.txt").exists());
        for (name, bytes) in Store::CORE_FILES.iter().zip(&before) {
            assert_eq!(&fs::read(report.path.join(name)).unwrap(), bytes, "{name}");
            assert_eq!(&fs::read(store.dir.join(name)).unwrap(), bytes, "{name}");
        }
        let _ = fs::remove_dir_all(&root);
    }
}

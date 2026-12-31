//! `qq restore <backup-folder>`: copy a saved backup's brain files and
//! `diary.txt` back to the real data folder.
//!
//! Before it writes anything, it copies the current brain and diary into
//! a fresh safety folder under the default backup root, using the same
//! `backup::run` code as `qq backup`. If that safety copy fails, nothing
//! changes. The backup it restores from is only read, never moved or
//! deleted. With no `--yes`, it reports what it would do and changes
//! nothing.

use crate::backup;
use crate::diary::diary_path;
use crate::store::{create_private_dir_all, Store};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Preview {
    pub backup: PathBuf,
    pub dest: PathBuf,
    pub safety: PathBuf,
    pub files: Vec<String>,
}

impl Preview {
    /// Plain lines: what would be restored, where it would write, and
    /// the safety copy it would make first.
    pub fn lines(&self) -> Vec<String> {
        vec![
            format!(
                "Would restore {} file{} from {} to {}",
                self.files.len(),
                if self.files.len() == 1 { "" } else { "s" },
                self.backup.display(),
                self.dest.display()
            ),
            format!("Safety copy first: {}", self.safety.display()),
            "Nothing changed. Run again with --yes to restore.".to_string(),
        ]
    }
}

#[derive(Debug)]
pub struct Report {
    pub backup: PathBuf,
    pub dest: PathBuf,
    pub safety: PathBuf,
    pub files: usize,
}

impl Report {
    /// One plain line: what was restored, how many files, and where the
    /// safety copy went.
    pub fn line(&self) -> String {
        format!(
            "Restored {} file{} from {} to {}; safety copy at {}",
            self.files,
            if self.files == 1 { "" } else { "s" },
            self.backup.display(),
            self.dest.display(),
            self.safety.display()
        )
    }
}

#[derive(Debug)]
pub enum Outcome {
    Preview(Preview),
    Done(Report),
}

fn write_replace_private(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let tmp = dest.with_file_name(format!(".{name}.restore-tmp"));
    let _ = fs::remove_file(&tmp);
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    {
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
    }
    if let Err(first) = fs::rename(&tmp, dest) {
        // Windows cannot rename over an existing file; replace it.
        if dest.exists() {
            fs::remove_file(dest)?;
            fs::rename(&tmp, dest)?;
        } else {
            let _ = fs::remove_file(&tmp);
            return Err(first);
        }
    }
    Ok(())
}

/// Restore `backup_dir` into `store.dir`. When `yes` is false, make no
/// change and return a Preview. When `yes` is true, make a safety copy
/// of the current data first, then write the restored files.
pub fn run(
    store: &Store,
    backup_dir: &Path,
    safety_root: &Path,
    stamp: &str,
    yes: bool,
) -> Result<Outcome, String> {
    if !backup_dir.is_dir() {
        return Err(format!(
            "backup folder not found: {}",
            backup_dir.display()
        ));
    }

    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for name in Store::CORE_FILES {
        let p = backup_dir.join(name);
        if fs::metadata(&p).map(|m| m.is_file()).unwrap_or(false) {
            files.push((name.to_string(), p));
        }
    }
    if files.is_empty() {
        return Err(format!(
            "no brain files in backup folder: {}",
            backup_dir.display()
        ));
    }
    let diary = backup_dir.join("diary.txt");
    if fs::metadata(&diary).map(|m| m.is_file()).unwrap_or(false) {
        files.push(("diary.txt".to_string(), diary));
    }

    let safety = safety_root.join(stamp);
    let preview = Preview {
        backup: backup_dir.to_path_buf(),
        dest: store.dir.clone(),
        safety,
        files: files.iter().map(|(n, _)| n.clone()).collect(),
    };
    if !yes {
        return Ok(Outcome::Preview(preview));
    }

    // Read every backup file first; the backup stays read-only.
    let mut contents: Vec<(String, Vec<u8>)> = Vec::new();
    for (name, src) in &files {
        let bytes = fs::read(src).map_err(|e| format!("could not read {}: {e}", src.display()))?;
        contents.push((name.clone(), bytes));
    }

    // Safety copy first, using the same code as `qq backup`. If it
    // fails, stop with nothing changed.
    let safety_report = backup::run(store, safety_root, stamp)
        .map_err(|e| format!("could not make safety copy first: {e}"))?;

    create_private_dir_all(&store.dir)
        .map_err(|e| format!("could not make data folder {}: {e}", store.dir.display()))?;

    for (name, bytes) in &contents {
        let dest = if name == "diary.txt" {
            diary_path(store)
        } else {
            store.dir.join(name)
        };
        write_replace_private(&dest, bytes)
            .map_err(|e| format!("could not write restored {name}: {e}"))?;
    }

    Ok(Outcome::Done(Report {
        backup: backup_dir.to_path_buf(),
        dest: store.dir.clone(),
        safety: safety_report.path,
        files: contents.len(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qumi-restore-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn born_store(tag: &str) -> (Store, PathBuf) {
        let root = temp_root(tag);
        let store = Store::new(root.join("home").join(".qumi"));
        store.setup().unwrap();
        fs::write(store.dir.join("diary.txt"), "--- 2026-12-31\n[facts] old diary\n").unwrap();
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

    /// Change the live data, save it as a backup, then change it again so
    /// restore has something real to put back and something to save first.
    fn changed_store_and_backup(tag: &str) -> (Store, PathBuf, PathBuf, PathBuf) {
        let (store, root) = born_store(tag);
        let backups = root.join("home").join("backups");
        // Old state gets saved as a backup.
        let old = snapshot(&store);
        let saved = backup::run(&store, &backups, "2026-12-30-1000").unwrap();
        // Live data changes after that backup.
        for (name, _) in &old {
            fs::write(store.dir.join(name), format!("live-before-restore {name}\n")).unwrap();
        }
        (store, root, saved.path, backups)
    }

    #[test]
    fn restore_writes_backup_files_and_keeps_old_data_in_safety_copy() {
        let (store, root, backup_dir, backups) =
            changed_store_and_backup("restore");
        let backup_before: Vec<(String, Vec<u8>)> = snapshot_from(&backup_dir);
        let old_live = snapshot(&store);

        let outcome = run(&store, &backup_dir, &backups, "2026-12-31-1200", true).unwrap();
        let report = match outcome {
            Outcome::Done(r) => r,
            other => panic!("expected Done, got {other:?}"),
        };
        assert_eq!(report.files, 7);
        assert_eq!(report.safety, backups.join("2026-12-31-1200"));
        let line = report.line();
        assert!(line.contains("Restored 7 files"), "{line}");
        assert!(line.contains(&backup_dir.display().to_string()), "{line}");
        assert!(line.contains(&store.dir.display().to_string()), "{line}");
        assert!(line.contains(&report.safety.display().to_string()), "{line}");

        // Restored files match the backup byte for byte.
        for (name, bytes) in &backup_before {
            assert_eq!(
                &fs::read(store.dir.join(name)).unwrap(),
                bytes,
                "restored {name} differs from backup"
            );
        }

        // Old live data landed in the safety copy.
        for (name, bytes) in &old_live {
            assert_eq!(
                &fs::read(report.safety.join(name)).unwrap(),
                bytes,
                "safety copy of {name} differs from old live data"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn no_yes_means_no_change_and_no_safety_folder() {
        let (store, root, backup_dir, backups) =
            changed_store_and_backup("noyes");
        let before = snapshot(&store);
        let backup_before = snapshot_from(&backup_dir);

        let outcome = run(&store, &backup_dir, &backups, "2026-12-31-1200", false).unwrap();
        let preview = match outcome {
            Outcome::Preview(p) => p,
            other => panic!("expected Preview, got {other:?}"),
        };
        let lines = preview.lines().join("\n");
        assert!(lines.contains("Would restore 7 files"), "{lines}");
        assert!(lines.contains(&store.dir.display().to_string()), "{lines}");
        assert!(lines.contains(&backups.join("2026-12-31-1200").display().to_string()), "{lines}");
        assert!(lines.contains("--yes"), "{lines}");

        // Old data is untouched and no safety folder was made.
        assert_eq!(snapshot(&store), before);
        assert!(!backups.join("2026-12-31-1200").exists());
        assert_eq!(snapshot_from(&backup_dir), backup_before);
        let _ = fs::remove_dir_all(&root);
    }

    fn snapshot_from(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        for name in Store::CORE_FILES {
            out.push((name.to_string(), fs::read(dir.join(name)).unwrap()));
        }
        out.push((
            "diary.txt".to_string(),
            fs::read(dir.join("diary.txt")).unwrap(),
        ));
        out
    }

    #[test]
    fn missing_backup_folder_is_refused_and_changes_nothing() {
        let (store, root) = born_store("missing");
        let before = snapshot(&store);
        let backups = root.join("home").join("backups");
        let missing = root.join("home").join("no-such-backup");
        let err = run(&store, &missing, &backups, "2026-12-31-1200", true).unwrap_err();
        assert!(err.contains("backup folder not found"), "{err}");
        assert_eq!(snapshot(&store), before);
        assert!(!backups.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_without_brain_files_is_refused_and_changes_nothing() {
        let (store, root) = born_store("nobrain");
        let before = snapshot(&store);
        let backups = root.join("home").join("backups");
        let empty = root.join("home").join("empty-backup");
        fs::create_dir_all(&empty).unwrap();
        fs::write(empty.join("diary.txt"), "only diary\n").unwrap();
        let err = run(&store, &empty, &backups, "2026-12-31-1200", true).unwrap_err();
        assert!(err.contains("no brain files"), "{err}");
        assert_eq!(snapshot(&store), before);
        assert!(!backups.exists());
        assert_eq!(fs::read_to_string(empty.join("diary.txt")).unwrap(), "only diary\n");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_safety_copy_stops_and_changes_nothing() {
        let (store, root, backup_dir, backups) = changed_store_and_backup("safetyfail");
        let before = snapshot(&store);
        let backup_before = snapshot_from(&backup_dir);
        // A plain file where the safety root must be makes the safety copy fail.
        let blocker = backups.join("blocker");
        fs::write(&blocker, "not a folder").unwrap();
        let err = run(&store, &backup_dir, &blocker, "2026-12-31-1200", true).unwrap_err();
        assert!(err.contains("could not make safety copy first"), "{err}");
        assert_eq!(snapshot(&store), before);
        assert_eq!(snapshot_from(&backup_dir), backup_before);
        assert_eq!(fs::read_to_string(&blocker).unwrap(), "not a folder");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn backup_folder_is_read_only_and_older_backups_stay_same() {
        let (store, root, backup_dir, backups) = changed_store_and_backup("readonly");
        let backup_before = snapshot_from(&backup_dir);
        let older = backups.join("2026-12-29-0900");
        fs::create_dir_all(&older).unwrap();
        fs::write(older.join("keep.txt"), "older backup stays").unwrap();

        let outcome = run(&store, &backup_dir, &backups, "2026-12-31-1200", true).unwrap();
        assert!(matches!(outcome, Outcome::Done(_)));
        // Source backup files are identical and still present.
        assert_eq!(snapshot_from(&backup_dir), backup_before);
        assert_eq!(fs::read_dir(&backup_dir).unwrap().count(), 7);
        // Earlier backup untouched.
        assert_eq!(
            fs::read_to_string(older.join("keep.txt")).unwrap(),
            "older backup stays"
        );
        assert_eq!(fs::read_dir(&older).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn same_stamp_safety_exists_refuses_and_changes_nothing() {
        let (store, root, backup_dir, backups) = changed_store_and_backup("samestamp");
        let before = snapshot(&store);
        fs::create_dir_all(backups.join("2026-12-31-1200")).unwrap();
        let err = run(&store, &backup_dir, &backups, "2026-12-31-1200", true).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(snapshot(&store), before);
        let _ = fs::remove_dir_all(&root);
    }
}

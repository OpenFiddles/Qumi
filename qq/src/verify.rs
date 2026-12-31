//! `qq verify [folder]`: read-only check of a backup folder, or of her
//! live data folder when no folder is given.
//!
//! It reads the six brain files and `diary.txt` (the same names `qq
//! backup` writes) and reports, per file, whether it is there and
//! readable, with its size in KB. A short counts line comes first and
//! one closing line says whether the folder is safe to restore from
//! (or, for the live folder, whether it is whole).
//!
//! Read-only: it writes no file and changes no brain or diary data.
//! A missing folder or a folder with no brain files is an honest
//! refusal (Err). Everything else is a Report; report.ok() is false
//! when any expected file is missing, unreadable or truncated.

use crate::store::Store;
use std::fs;
use std::path::{Path, PathBuf};

/// File that `qq backup` copies beside the brain files when it exists.
pub const DIARY_FILE: &str = "diary.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileState {
    Ok,
    Missing,
    Unreadable(String),
    Invalid(String),
}

impl FileState {
    pub fn ok(&self) -> bool {
        matches!(self, FileState::Ok)
    }

    fn problem(&self) -> Option<String> {
        match self {
            FileState::Ok => None,
            FileState::Missing => Some("missing".to_string()),
            FileState::Unreadable(e) => Some(format!("unreadable: {e}")),
            FileState::Invalid(e) => Some(format!("not valid: {e}")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileCheck {
    pub name: String,
    pub state: FileState,
    pub bytes: u64,
}

#[derive(Debug)]
pub struct Report {
    pub folder: PathBuf,
    pub live: bool,
    pub files: Vec<FileCheck>,
}

/// Size in KB, rounded up so a non-empty file is never 0 KB.
fn kb(bytes: u64) -> u64 {
    (bytes + 1023) / 1024
}

impl Report {
    pub fn expected(&self) -> usize {
        self.files.len()
    }

    pub fn found(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.state != FileState::Missing)
            .count()
    }

    pub fn readable(&self) -> usize {
        self.files.iter().filter(|f| f.state.ok()).count()
    }

    pub fn ok(&self) -> bool {
        self.files.iter().all(|f| f.state.ok())
    }

    /// One counts line: files found, files expected, files readable.
    pub fn counts_line(&self) -> String {
        format!(
            "files found: {}, expected: {}, readable: {}",
            self.found(),
            self.expected(),
            self.readable()
        )
    }

    /// One line per file: present and readable with its size, or the
    /// honest reason it is not.
    pub fn file_lines(&self) -> Vec<String> {
        self.files
            .iter()
            .map(|f| match &f.state {
                FileState::Ok => format!("  {}: readable, {} KB", f.name, kb(f.bytes)),
                other => format!(
                    "  {}: {}",
                    f.name,
                    other.problem().unwrap_or_else(|| "unknown".into())
                ),
            })
            .collect()
    }

    fn problems(&self) -> String {
        self.files
            .iter()
            .filter_map(|f| {
                f.state
                    .problem()
                    .map(|p| format!("{} {}", f.name, p))
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// One plain closing line: safe to restore, or why not.
    pub fn closing_line(&self) -> String {
        if self.ok() {
            if self.live {
                format!("Live data folder is whole: {}", self.folder.display())
            } else {
                format!("Safe to restore from {}", self.folder.display())
            }
        } else if self.live {
            format!(
                "Live data folder is NOT whole: {} ({})",
                self.folder.display(),
                self.problems()
            )
        } else {
            format!(
                "NOT safe to restore from {}: {}",
                self.folder.display(),
                self.problems()
            )
        }
    }

    /// All output lines in order: counts, per file, closing.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![self.counts_line()];
        out.extend(self.file_lines());
        out.push(self.closing_line());
        out
    }
}

/// Check `folder` read-only. `live` only changes the wording (live data
/// folder vs backup folder). Err is a clean refusal: no such folder, or
/// no brain files at all in it.
pub fn run(folder: &Path, live: bool) -> Result<Report, String> {
    if !folder.is_dir() {
        return Err(format!(
            "{} not found: {}",
            if live { "data folder" } else { "folder" },
            folder.display()
        ));
    }

    let mut names: Vec<String> = Store::CORE_FILES.iter().map(|n| n.to_string()).collect();
    names.push(DIARY_FILE.to_string());

    let core_present = Store::CORE_FILES
        .iter()
        .filter(|n| {
            fs::metadata(folder.join(n))
                .map(|m| m.is_file())
                .unwrap_or(false)
        })
        .count();
    if core_present == 0 {
        return Err(format!(
            "no brain files in {}: {}",
            if live { "data folder" } else { "folder" },
            folder.display()
        ));
    }

    let mut files: Vec<FileCheck> = Vec::new();
    for name in &names {
        let path = folder.join(name);
        if !fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
            files.push(FileCheck {
                name: name.clone(),
                state: FileState::Missing,
                bytes: 0,
            });
            continue;
        }
        match fs::read(&path) {
            Ok(bytes) => files.push(FileCheck {
                name: name.clone(),
                state: FileState::Ok,
                bytes: bytes.len() as u64,
            }),
            Err(e) => files.push(FileCheck {
                name: name.clone(),
                state: FileState::Unreadable(e.to_string()),
                bytes: 0,
            }),
        }
    }

    // Structural check of the brain files, using the same rule her
    // live loader uses: .quPhonics and .quKnowledge must parse and
    // must not be truncated. Attach the reason to the file it names.
    let core_all_readable = files
        .iter()
        .filter(|f| f.name != DIARY_FILE)
        .all(|f| f.state.ok());
    if core_all_readable {
        if let Err(reason) = Store::validate_dir(folder) {
            let target = if reason.contains(".quKnowledge") {
                ".quKnowledge"
            } else if reason.contains(".qumi") {
                ".qumi"
            } else {
                ".quPhonics"
            };
            if let Some(check) = files.iter_mut().find(|f| f.name == target) {
                if check.state.ok() {
                    check.state = FileState::Invalid(reason);
                }
            }
        }
    }

    Ok(Report {
        folder: folder.to_path_buf(),
        live,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup;
    use std::fs;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qumi-verify-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn born_store(tag: &str) -> (Store, PathBuf) {
        let root = temp_root(tag);
        let store = Store::new(root.join("home").join(".qumi"));
        store.setup().unwrap();
        fs::write(
            store.dir.join("diary.txt"),
            "--- 2026-12-30 (unix 1798641000)\n[facts]\nnote=test diary\n",
        )
        .unwrap();
        (store, root)
    }

    fn dir_snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().is_file())
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
            .into_iter()
            .map(|n| {
                let bytes = fs::read(dir.join(&n)).unwrap();
                (n, bytes)
            })
            .collect()
    }

    fn good_backup(tag: &str) -> (Store, PathBuf, PathBuf, PathBuf) {
        let (store, root) = born_store(tag);
        let backups = root.join("home").join("backups");
        let saved = backup::run(&store, &backups, "2026-12-30-1430").unwrap();
        (store, root, saved.path, backups)
    }

    #[test]
    fn good_backup_folder_passes_and_is_read_only() {
        let (store, root, backup_dir, backups) = good_backup("good");
        let backup_before = dir_snapshot(&backup_dir);
        let live_before = dir_snapshot(&store.dir);
        let backups_before = dir_snapshot(&backups);

        let report = run(&backup_dir, false).unwrap();
        assert!(report.ok(), "{:?}", report.lines());
        assert_eq!(report.found(), 7);
        assert_eq!(report.expected(), 7);
        assert_eq!(report.readable(), 7);
        assert_eq!(report.counts_line(), "files found: 7, expected: 7, readable: 7");
        let lines = report.lines();
        assert_eq!(lines.len(), 1 + 7 + 1);
        assert!(lines[0].starts_with("files found: 7"));
        for name in Store::CORE_FILES.iter().chain(["diary.txt"].iter()) {
            assert!(
                lines.iter().any(|l| l.trim_start().starts_with(&format!("{name}: readable, "))
                    && l.contains(" KB")),
                "missing per-file line for {name}: {lines:?}"
            );
        }
        let closing = lines.last().unwrap();
        assert!(closing.starts_with("Safe to restore from "), "{closing}");
        assert!(closing.contains(&backup_dir.display().to_string()), "{closing}");

        // Read-only: nothing in the backup, live data or backups changed.
        assert_eq!(dir_snapshot(&backup_dir), backup_before);
        assert_eq!(dir_snapshot(&store.dir), live_before);
        assert_eq!(dir_snapshot(&backups), backups_before);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_with_a_file_removed_fails() {
        let (_store, root, backup_dir, _backups) = good_backup("removed");
        fs::remove_file(backup_dir.join(".quMath")).unwrap();

        let report = run(&backup_dir, false).unwrap();
        assert!(!report.ok());
        assert_eq!(report.found(), 6);
        assert_eq!(report.expected(), 7);
        assert_eq!(report.readable(), 6);
        assert_eq!(report.counts_line(), "files found: 6, expected: 7, readable: 6");
        let lines = report.lines();
        assert!(lines.iter().any(|l| l.trim() == ".quMath: missing"), "{lines:?}");
        let closing = lines.last().unwrap();
        assert!(closing.starts_with("NOT safe to restore from "), "{closing}");
        assert!(closing.contains(".quMath missing"), "{closing}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_without_diary_fails() {
        let (_store, root, backup_dir, _backups) = good_backup("nodiary");
        fs::remove_file(backup_dir.join("diary.txt")).unwrap();

        let report = run(&backup_dir, false).unwrap();
        assert!(!report.ok());
        assert_eq!(report.found(), 6);
        assert_eq!(report.readable(), 6);
        let lines = report.lines();
        assert!(lines.iter().any(|l| l.trim() == "diary.txt: missing"), "{lines:?}");
        let closing = lines.last().unwrap();
        assert!(closing.starts_with("NOT safe to restore from "), "{closing}");
        assert!(closing.contains("diary.txt missing"), "{closing}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_with_a_cut_down_brain_file_fails() {
        let (_store, root, backup_dir, _backups) = good_backup("cutdown");
        // Cut .quPhonics down to three chunks: readable text, but truncated.
        fs::write(
            backup_dir.join(".quPhonics"),
            "alpha\t0.5000\t1\t0\t0.5000\nbeta\t0.5000\t1\t0\t0.5000\ngamma\t0.5000\t1\t0\t0.5000\n",
        )
        .unwrap();

        let report = run(&backup_dir, false).unwrap();
        assert!(!report.ok());
        assert_eq!(report.found(), 7);
        assert_eq!(report.expected(), 7);
        assert_eq!(report.readable(), 6);
        assert_eq!(report.counts_line(), "files found: 7, expected: 7, readable: 6");
        let lines = report.lines();
        let phonics = lines
            .iter()
            .find(|l| l.trim_start().starts_with(".quPhonics:"))
            .expect("line for .quPhonics");
        assert!(phonics.contains("not valid"), "{phonics}");
        assert!(phonics.contains("only 3 chunks"), "{phonics}");
        let closing = lines.last().unwrap();
        assert!(closing.starts_with("NOT safe to restore from "), "{closing}");
        assert!(closing.contains(".quPhonics"), "{closing}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn damaged_qu_knowledge_line_fails() {
        let (_store, root, backup_dir, _backups) = good_backup("badknowledge");
        fs::write(
            backup_dir.join(".quKnowledge"),
            "garbage line with no tabs\n",
        )
        .unwrap();

        let report = run(&backup_dir, false).unwrap();
        assert!(!report.ok());
        assert_eq!(report.readable(), 6);
        let lines = report.lines();
        let knowledge = lines
            .iter()
            .find(|l| l.trim_start().starts_with(".quKnowledge:"))
            .expect("line for .quKnowledge");
        assert!(knowledge.contains("not valid"), "{knowledge}");
        let closing = lines.last().unwrap();
        assert!(closing.starts_with("NOT safe to restore from "), "{closing}");
        assert!(closing.contains(".quKnowledge"), "{closing}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn live_data_folder_is_checked_the_same_way() {
        let (store, root) = born_store("live");
        let before = dir_snapshot(&store.dir);

        let report = run(&store.dir, true).unwrap();
        assert!(report.ok(), "{:?}", report.lines());
        assert_eq!(report.found(), 7);
        assert_eq!(report.readable(), 7);
        assert!(report
            .closing_line()
            .starts_with("Live data folder is whole: "));
        // Read-only on her live data too.
        assert_eq!(dir_snapshot(&store.dir), before);

        // Damage the live brain: verify now says it is not whole.
        fs::write(store.dir.join(".quPhonics"), "alpha\t0.5000\t1\t0\t0.5000\n").unwrap();
        let report = run(&store.dir, true).unwrap();
        assert!(!report.ok());
        assert_eq!(report.found(), 7);
        assert_eq!(report.readable(), 6);
        let closing = report.closing_line();
        assert!(closing.starts_with("Live data folder is NOT whole: "), "{closing}");
        assert!(closing.contains(".quPhonics"), "{closing}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_folder_and_folder_without_brain_files_are_refused() {
        let (store, root) = born_store("refuse");

        let missing = root.join("no-such-folder");
        let err = run(&missing, false).unwrap_err();
        assert!(err.contains("folder not found"), "{err}");
        assert!(err.contains(&missing.display().to_string()), "{err}");

        let empty = root.join("empty-backup");
        fs::create_dir_all(&empty).unwrap();
        fs::write(empty.join("diary.txt"), "only diary\n").unwrap();
        let err = run(&empty, false).unwrap_err();
        assert!(err.contains("no brain files in folder"), "{err}");
        // The empty folder is untouched.
        assert_eq!(fs::read_to_string(empty.join("diary.txt")).unwrap(), "only diary\n");
        assert_eq!(fs::read_dir(&empty).unwrap().count(), 1);

        let missing_live = root.join("no-live-data");
        let err = run(&missing_live, true).unwrap_err();
        assert!(err.contains("data folder not found"), "{err}");

        let _ = fs::remove_dir_all(&root);
        let _ = store;
    }
}

//! `.neurons` — Qumi's whole self in one file.
//!
//! `qq export [path]` bundles ALL her data files (.qumi, .qumi-config,
//! .quPhonics, .quKnowledge, .quMath, .quThink — whichever exist) into a
//! single binary-safe container. `qq import <file.neurons>` is its pair:
//! she can move devices and still be herself.
//!
//! Format v1 (hand-rolled, std only, no dependencies):
//!
//! ```text
//! QQNEURONS1\n                          magic + format version
//! format=1\n
//! qq_version=0.2.0\n
//! exported_unix=<seconds since epoch>\n
//! files=<n>\n
//! file=<name>\t<byte length>\t<fnv1a64 hex>\n    one line per file
//! manifest_checksum=<fnv1a64 hex>\n     checksum of every byte before this line
//! end-manifest\n
//! <payload bytes, concatenated in manifest order, exactly <length> each>
//! ```
//!
//! Payloads are length-prefixed by the manifest, so file contents may be
//! any bytes. Checksums are FNV-1a 64-bit (corruption detection, not
//! cryptography — a .neurons file is her memory, treat it like a diary).
//!
//! Safety rules:
//! - Export refuses to overwrite an existing file unless `--force`.
//!   Writes are atomic (temp file in the same directory + rename).
//! - Import verifies magic, format version, manifest checksum, every
//!   file length and checksum, and that names are exactly her known
//!   data files (no path traversal) BEFORE touching anything.
//! - Import refuses if a Qumi already lives in the data dir unless
//!   `--force`; with `--force` her current files are first backed up
//!   to `<data-dir>/backup-<unix>/`.

use crate::store::Store;
use std::fs;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const FORMAT_VERSION: u32 = 1;
const MAGIC: &[u8] = b"QQNEURONS1\n";
/// The only names allowed inside a .neurons file — her data files.
pub const HER_FILES: [&str; 6] = [
    ".qumi",
    ".qumi-config",
    ".quPhonics",
    ".quKnowledge",
    ".quMath",
    ".quThink",
];

fn invalid(msg: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidData, msg.into())
}

/// FNV-1a 64-bit. Corruption detection, not cryptography.
pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManifestEntry {
    pub name: String,
    pub len: u64,
    pub checksum: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub format: u32,
    pub qq_version: String,
    pub exported_unix: u64,
    pub entries: Vec<ManifestEntry>,
    /// Sync metadata (v0.4, optional in older files).
    pub device_id: String,
    pub brain_version: String,
    pub episode_count: u64,
}

#[derive(Debug)]
pub struct ExportReport {
    pub path: PathBuf,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug)]
pub struct ImportReport {
    pub files: usize,
    pub bytes: u64,
    pub exported_unix: u64,
    pub qq_version: String,
    pub backup_dir: Option<PathBuf>,
}

/// Decide the export destination: default `./qumi.neurons`; an existing
/// directory gets `qumi.neurons` inside it; a path without the
/// `.neurons` extension gets it appended (so she is never exported
/// into a mystery file).
pub fn export_path(given: Option<&str>) -> PathBuf {
    match given {
        None => PathBuf::from("qumi.neurons"),
        Some(p) => {
            let path = PathBuf::from(p);
            if path.is_dir() {
                path.join("qumi.neurons")
            } else if p.ends_with(".neurons") {
                path
            } else {
                PathBuf::from(format!("{p}.neurons"))
            }
        }
    }
}

fn file_purpose(name: &str) -> &'static str {
    match name {
        ".qumi" => "identity / base params",
        ".qumi-config" => "settings (budgets, tasks/tools/pc lines)",
        ".quPhonics" => "learned vocabulary chunks",
        ".quKnowledge" => "association weights between chunks",
        ".quMath" => "episodes + last path/sequence scratch",
        ".quThink" => "mood/curiosity/exchanges/confidence history",
        _ => "her data",
    }
}

/// `qq export --checklist [path]` — read-only privacy facts before a
/// real export: exactly which of her files would leave, their sizes,
/// the manifest metadata that rides along, what stays home, and
/// whether the destination would refuse. Nothing is exported,
/// written, or changed; her live brain is untouched.
pub fn checklist(store: &Store, dest: &Path) -> std::io::Result<String> {
    if !store.is_born() {
        return Err(invalid(
            "Qumi does not live here yet — run `qq setup` first",
        ));
    }
    let mut included: Vec<(&str, u64)> = Vec::new();
    let mut missing: Vec<&str> = Vec::new();
    let mut episode_count: u64 = 0;
    for name in HER_FILES {
        let path = store.dir.join(name);
        if path.exists() {
            let data = fs::read(&path)?;
            if name == ".quMath" {
                episode_count = String::from_utf8_lossy(&data)
                    .lines()
                    .filter(|l| l.starts_with("episode="))
                    .count() as u64;
            }
            included.push((name, data.len() as u64));
        } else {
            missing.push(name);
        }
    }
    if included.is_empty() {
        return Err(invalid("no Qumi data files found to export"));
    }
    let payload_bytes: u64 = included.iter().map(|(_, len)| len).sum();

    // Everything else at the top of her home stays home: diary,
    // qq.agent layout, QBit homes, backups — names only, read-only.
    let mut stays: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(&store.dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if HER_FILES.contains(&name.as_str()) {
                continue;
            }
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            stays.push(if is_dir { format!("{name}/") } else { name });
        }
    }
    stays.sort();

    let device_id = store
        .config_get("device_id")
        .unwrap_or_else(|| "unknown-device".to_string());

    let mut out = String::new();
    out.push_str("[facts] read-only checklist — nothing exported, nothing changed\n");
    out.push_str(&format!(
        "would include: {} file(s), {payload_bytes} payload bytes (plus a small manifest)\n",
        included.len()
    ));
    for (name, len) in &included {
        out.push_str(&format!("  {name} ({len} bytes) — {}\n", file_purpose(name)));
    }
    if missing.is_empty() {
        out.push_str("missing: none — all her data files are present\n");
    } else {
        out.push_str(&format!(
            "missing (absent, so not included): {}\n",
            missing.join(", ")
        ));
    }
    out.push_str(&format!(
        "manifest would also carry: format={FORMAT_VERSION}, qq_version={}, exported time, device_id={device_id}, brain_version={}, episode_count={episode_count}\n",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_VERSION")
    ));
    if stays.is_empty() {
        out.push_str("stays home (not in .neurons): nothing else in her home\n");
    } else {
        let shown = stays.len().min(20);
        let mut line = stays[..shown].join(", ");
        if stays.len() > shown {
            line.push_str(&format!(", +{} more", stays.len() - shown));
        }
        out.push_str(&format!("stays home (not in .neurons): {line}\n"));
    }
    if dest.exists() {
        out.push_str(&format!(
            "destination {} already exists — a real export would refuse without --force\n",
            dest.display()
        ));
    } else {
        out.push_str(&format!(
            "destination {} does not exist yet — a real export would create it\n",
            dest.display()
        ));
    }
    out.push_str(
        "warning: .neurons is NOT encrypted — checksums catch corruption, not secrecy. Anyone with the file can read her memory; keep it like a diary.\n",
    );
    Ok(out)
}

/// Bundle all her existing data files into one `.neurons` file.
pub fn export(store: &Store, dest: &Path, force: bool) -> std::io::Result<ExportReport> {
    if !store.is_born() {
        return Err(invalid(
            "Qumi does not live here yet — run `qq setup` first",
        ));
    }
    if dest.exists() && !force {
        return Err(Error::new(
            ErrorKind::AlreadyExists,
            format!(
                "{} already exists — refusing to overwrite her exported self (use --force)",
                dest.display()
            ),
        ));
    }

    let mut payloads: Vec<(String, Vec<u8>)> = Vec::new();
    for name in HER_FILES {
        let path = store.dir.join(name);
        if path.exists() {
            payloads.push((name.to_string(), fs::read(&path)?));
        }
    }
    if payloads.is_empty() {
        return Err(invalid("no Qumi data files found to export"));
    }

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(format!("format={FORMAT_VERSION}\n").as_bytes());
    out.extend_from_slice(
        format!("qq_version={}\n", env!("CARGO_PKG_VERSION")).as_bytes(),
    );
    out.extend_from_slice(format!("exported_unix={}\n", now_unix()).as_bytes());
    // Sync metadata: which device, which brain version, how much life.
    let device_id = store
        .config_get("device_id")
        .unwrap_or_else(|| "unknown-device".to_string());
    let episode_count = payloads
        .iter()
        .find(|(name, _)| name == ".quMath")
        .map(|(_, data)| {
            String::from_utf8_lossy(data)
                .lines()
                .filter(|l| l.starts_with("episode="))
                .count() as u64
        })
        .unwrap_or(0);
    out.extend_from_slice(format!("device_id={device_id}\n").as_bytes());
    out.extend_from_slice(
        format!("brain_version={}\n", env!("CARGO_PKG_VERSION")).as_bytes(),
    );
    out.extend_from_slice(format!("episode_count={episode_count}\n").as_bytes());
    out.extend_from_slice(format!("files={}\n", payloads.len()).as_bytes());
    for (name, data) in &payloads {
        out.extend_from_slice(
            format!("file={name}\t{}\t{:016x}\n", data.len(), fnv1a64(data)).as_bytes(),
        );
    }
    let manifest_checksum = fnv1a64(&out);
    out.extend_from_slice(format!("manifest_checksum={manifest_checksum:016x}\n").as_bytes());
    out.extend_from_slice(b"end-manifest\n");
    for (_, data) in &payloads {
        out.extend_from_slice(data);
    }

    // Atomic: temp file beside the destination, then rename.
    let parent = dest.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension(format!("neurons.tmp-{}", std::process::id()));
    fs::write(&tmp, &out)?;
    if let Err(e) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    Ok(ExportReport {
        path: dest.to_path_buf(),
        files: payloads.len(),
        bytes: out.len() as u64,
    })
}

/// Parse and fully verify a `.neurons` file. Returns manifest + payloads.
/// Nothing is written anywhere by this function.
pub fn parse(data: &[u8]) -> std::io::Result<(Manifest, Vec<(String, Vec<u8>)>)> {
    if !data.starts_with(MAGIC) {
        return Err(invalid("not a .neurons file (bad magic)"));
    }
    let rest = &data[MAGIC.len()..];
    let end_marker = b"end-manifest\n";
    let end_pos = find_subslice(rest, end_marker)
        .ok_or_else(|| invalid("corrupt .neurons: manifest never ends"))?;
    let manifest_bytes = &rest[..end_pos];
    let payload_start = MAGIC.len() + end_pos + end_marker.len();

    let manifest_text = std::str::from_utf8(manifest_bytes)
        .map_err(|_| invalid("corrupt .neurons: manifest is not UTF-8"))?;

    let mut format: Option<u32> = None;
    let mut qq_version = String::new();
    let mut exported_unix: u64 = 0;
    let mut declared_files: Option<usize> = None;
    let mut entries: Vec<ManifestEntry> = Vec::new();
    let mut manifest_checksum: Option<u64> = None;
    let mut device_id = String::new();
    let mut brain_version = String::new();
    let mut episode_count: u64 = 0;
    let mut checksum_line_start: Option<usize> = None;

    let mut offset = MAGIC.len();
    for line in manifest_text.lines() {
        let line_start = offset;
        offset += line.len() + 1; // + '\n'
        if let Some(v) = line.strip_prefix("format=") {
            format = v.parse().ok();
        } else if let Some(v) = line.strip_prefix("qq_version=") {
            qq_version = v.to_string();
        } else if let Some(v) = line.strip_prefix("exported_unix=") {
            exported_unix = v.parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("device_id=") {
            device_id = v.to_string();
        } else if let Some(v) = line.strip_prefix("brain_version=") {
            brain_version = v.to_string();
        } else if let Some(v) = line.strip_prefix("episode_count=") {
            episode_count = v.parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("files=") {
            declared_files = v.parse().ok();
        } else if let Some(v) = line.strip_prefix("file=") {
            let parts: Vec<&str> = v.split('\t').collect();
            if parts.len() != 3 {
                return Err(invalid(format!("corrupt .neurons: bad file line {line:?}")));
            }
            let name = parts[0].to_string();
            if !HER_FILES.contains(&name.as_str()) {
                return Err(invalid(format!(
                    "refusing .neurons: unexpected file {name:?} inside (only her data files allowed)"
                )));
            }
            if entries.iter().any(|e: &ManifestEntry| e.name == name) {
                return Err(invalid(format!(
                    "corrupt .neurons: duplicate file {name:?}"
                )));
            }
            let len: u64 = parts[1]
                .parse()
                .map_err(|_| invalid("corrupt .neurons: bad file length"))?;
            let checksum = u64::from_str_radix(parts[2], 16)
                .map_err(|_| invalid("corrupt .neurons: bad file checksum"))?;
            entries.push(ManifestEntry { name, len, checksum });
        } else if let Some(v) = line.strip_prefix("manifest_checksum=") {
            manifest_checksum = u64::from_str_radix(v, 16).ok();
            checksum_line_start = Some(line_start);
        } else if !line.is_empty() {
            return Err(invalid(format!(
                "corrupt .neurons: unknown manifest line {line:?}"
            )));
        }
    }

    let format = format.ok_or_else(|| invalid("corrupt .neurons: no format version"))?;
    if format != FORMAT_VERSION {
        return Err(invalid(format!(
            "unsupported .neurons format {format} (this qq understands format {FORMAT_VERSION})"
        )));
    }
    if let Some(declared) = declared_files {
        if declared != entries.len() {
            return Err(invalid(
                "corrupt .neurons: file count does not match manifest",
            ));
        }
    }
    let expected_manifest_checksum =
        manifest_checksum.ok_or_else(|| invalid("corrupt .neurons: no manifest checksum"))?;
    let checksum_line_start =
        checksum_line_start.ok_or_else(|| invalid("corrupt .neurons: no manifest checksum"))?;
    if fnv1a64(&data[..checksum_line_start]) != expected_manifest_checksum {
        return Err(invalid(
            "corrupt .neurons: manifest checksum mismatch — refusing to import",
        ));
    }

    // Payloads: exactly the declared lengths, checksums must match,
    // and no trailing bytes.
    let mut payloads = Vec::new();
    let mut pos = payload_start;
    for entry in &entries {
        let len = usize::try_from(entry.len)
            .map_err(|_| invalid("corrupt .neurons: file too large"))?;
        let end = pos
            .checked_add(len)
            .filter(|&e| e <= data.len())
            .ok_or_else(|| invalid("corrupt .neurons: payload shorter than manifest"))?;
        let bytes = &data[pos..end];
        if fnv1a64(bytes) != entry.checksum {
            return Err(invalid(format!(
                "corrupt .neurons: checksum mismatch for {} — refusing to import",
                entry.name
            )));
        }
        payloads.push((entry.name.clone(), bytes.to_vec()));
        pos = end;
    }
    if pos != data.len() {
        return Err(invalid("corrupt .neurons: trailing bytes after payloads"));
    }
    if !entries.iter().any(|e| e.name == ".qumi") {
        return Err(invalid(
            "refusing .neurons: no .qumi identity file inside — that is not a whole Qumi",
        ));
    }

    Ok((
        Manifest {
            format,
            qq_version,
            exported_unix,
            entries,
            device_id,
            brain_version,
            episode_count,
        },
        payloads,
    ))
}

/// Read-only preview of a `.neurons` file (restore drill): fully
/// verifies magic, manifest and every payload checksum via `parse`,
/// then reports what an import WOULD bring in — without writing,
/// merging, or touching the live brain in `store` at all. Also
/// surfaces the same older/diverged warnings sync uses, so Alyshia
/// can look before she ever decides to restore over a live Qumi.
pub fn preview(store: &Store, src: &Path) -> std::io::Result<String> {
    let data = fs::read(src)?;
    let (manifest, payloads) = parse(&data)?;
    let payload_bytes: u64 = payloads.iter().map(|(_, b)| b.len() as u64).sum();
    let mut out = String::new();
    out.push_str(&format!("preview only — nothing was imported or changed\n"));
    out.push_str(&format!("  file         : {} ({} bytes on disk)\n", src.display(), data.len()));
    out.push_str(&format!("  format       : {} · exported by qq {}\n", manifest.format, manifest.qq_version));
    if manifest.exported_unix > 0 {
        out.push_str(&format!("  exported     : {} (unix {})\n",
            crate::store::format_date(manifest.exported_unix), manifest.exported_unix));
    } else {
        out.push_str("  exported     : unknown (no timestamp in manifest)\n");
    }
    if !manifest.device_id.is_empty() {
        out.push_str(&format!("  from device  : {}\n", manifest.device_id));
    }
    if manifest.episode_count > 0 {
        out.push_str(&format!("  episodes     : {} at export time\n", manifest.episode_count));
    }
    out.push_str(&format!("  verified     : manifest + {} file checksums OK ({} payload bytes)\n",
        manifest.entries.len(), payload_bytes));
    for entry in &manifest.entries {
        out.push_str(&format!("    - {} ({} bytes, checksum {:016x})\n",
            entry.name, entry.len, entry.checksum));
    }
    if store.is_born() {
        out.push_str("  live Qumi    : one already lives here — a real import would refuse without --force (which backs her up first)\n");
        if let Some(warning) = sync_conflict(store, &manifest) {
            out.push_str(&format!("  heads-up     : {warning}\n"));
        }
    } else {
        out.push_str("  live Qumi    : none here yet — a real import would move her in fresh\n");
    }
    out.push_str("  to restore   : qq import <file.neurons> [--force]\n");
    Ok(out)
}

/// Restore a `.neurons` file into the store's data dir. Verifies first,
/// refuses over an existing Qumi unless `force`, and with `force` backs
/// her current files up to `<data-dir>/backup-<unix>/` before restoring.
pub fn import(store: &Store, src: &Path, force: bool) -> std::io::Result<ImportReport> {
    let data = fs::read(src)?;
    let (manifest, payloads) = parse(&data)?;

    let existing = store.is_born();
    if existing && !force {
        return Err(Error::new(
            ErrorKind::AlreadyExists,
            "a Qumi already lives here — refusing to overwrite her memory (use --force; her current files will be backed up first)",
        ));
    }

    fs::create_dir_all(&store.dir)?;
    let mut backup_dir = None;
    if existing {
        let backup = store.dir.join(format!("backup-{}", now_unix()));
        fs::create_dir_all(&backup)?;
        for name in HER_FILES {
            let current = store.dir.join(name);
            if current.exists() {
                fs::copy(&current, backup.join(name))?;
            }
        }
        backup_dir = Some(backup);
    }

    // Write each file atomically (temp + rename in the same dir).
    let mut total: u64 = 0;
    for (name, bytes) in &payloads {
        let dest = store.dir.join(name);
        let tmp = store
            .dir
            .join(format!("{name}.tmp-{}", std::process::id()));
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, &dest)?;
        total += bytes.len() as u64;
    }

    // Record the move in her episodic memory.
    if let Ok(mut brain) = store.load() {
        brain.episodes.push(crate::brain::Episode {
            unix: now_unix(),
            source: "import".to_string(),
            chunks: vec!["import".to_string()],
        });
        let _ = store.save(&brain);
    }

    Ok(ImportReport {
        files: payloads.len(),
        bytes: total,
        exported_unix: manifest.exported_unix,
        qq_version: manifest.qq_version,
        backup_dir,
    })
}


// ---------- Sync (v0.4): phone <-> PC, conflict-safe ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    Merge,
    Replace,
}

#[derive(Debug)]
pub struct SyncReport {
    pub mode: SyncMode,
    pub conflict_warning: Option<String>,
    pub merged_associations: usize,
    pub merged_episodes: usize,
    pub backup_dir: Option<PathBuf>,
    pub device_id: String,
    pub exported_unix: u64,
}

/// Inspect a .neurons file against the current Qumi: is it older,
/// diverged (episodes she doesn't have / she has episodes it
/// doesn't), or a clean newer copy? Returns a plain warning.
pub fn sync_conflict(store: &Store, manifest: &Manifest) -> Option<String> {
    if !store.is_born() {
        return None;
    }
    let Ok(brain) = store.load() else { return None };
    let last_episode = brain.episodes.iter().map(|e| e.unix).max().unwrap_or(0);
    let mut warnings = Vec::new();
    if manifest.exported_unix > 0 && manifest.exported_unix < last_episode {
        warnings.push(format!(
            "incoming .neurons was exported at unix {} but this Qumi has episodes up to {} — it looks OLDER than her current life",
            manifest.exported_unix, last_episode
        ));
    }
    if manifest.episode_count > 0
        && (manifest.episode_count as usize) < brain.episodes.len()
    {
        warnings.push(format!(
            "incoming has {} episodes, this Qumi has {} — diverged or older copy",
            manifest.episode_count,
            brain.episodes.len()
        ));
    }
    if !manifest.device_id.is_empty()
        && manifest.device_id != "unknown-device"
        && store.config_get("device_id").as_deref() != Some(manifest.device_id.as_str())
    {
        warnings.push(format!(
            "incoming came from device {:?} — a different home than this one",
            manifest.device_id
        ));
    }
    if warnings.is_empty() {
        None
    } else {
        Some(warnings.join("; "))
    }
}

/// `qq sync import <file> --merge|--replace [--force]`:
/// merge = association union (shared links averaged, unique links
/// kept), episodes union, backup first. replace = import --force.
/// Without an explicit mode flag the caller must not call this —
/// sync never silently overwrites her.
pub fn sync_import(
    store: &Store,
    src: &Path,
    mode: SyncMode,
) -> std::io::Result<SyncReport> {
    let data = fs::read(src)?;
    let (manifest, payloads) = parse(&data)?;
    let warning = sync_conflict(store, &manifest);
    match mode {
        SyncMode::Replace => {
            let report = import(store, src, true)?;
            Ok(SyncReport {
                mode,
                conflict_warning: warning,
                merged_associations: 0,
                merged_episodes: 0,
                backup_dir: report.backup_dir,
                device_id: manifest.device_id,
                exported_unix: manifest.exported_unix,
            })
        }
        SyncMode::Merge => {
            if !store.is_born() {
                // Nothing to merge with: plain import.
                let report = import(store, src, false)?;
                return Ok(SyncReport {
                    mode,
                    conflict_warning: warning,
                    merged_associations: 0,
                    merged_episodes: 0,
                    backup_dir: report.backup_dir,
                    device_id: manifest.device_id,
                    exported_unix: manifest.exported_unix,
                });
            }
            // Backup her current files first, always.
            let backup = store.dir.join(format!("backup-sync-{}", now_unix()));
            fs::create_dir_all(&backup)?;
            for name in HER_FILES {
                let current = store.dir.join(name);
                if current.exists() {
                    fs::copy(&current, backup.join(name))?;
                }
            }
            // Load incoming brain via a temp store.
            let tmp_dir = store.dir.join(format!(".sync-tmp-{}", std::process::id()));
            let _ = fs::remove_dir_all(&tmp_dir);
            fs::create_dir_all(&tmp_dir)?;
            for (name, bytes) in &payloads {
                fs::write(tmp_dir.join(name), bytes)?;
            }
            let incoming_store = Store::new(tmp_dir.clone());
            let incoming = incoming_store.load()?;
            let _ = fs::remove_dir_all(&tmp_dir);

            let mut brain = store.load()?;
            let assoc_before = brain.association_count();
            let episodes_before = brain.episodes.len();
            // Nodes: union, keep the stronger caring.
            for (name, node) in &incoming.nodes {
                let entry = brain.nodes.entry(name.clone()).or_insert_with(|| node.clone());
                entry.interest = entry.interest.max(node.interest);
                entry.importance = entry.importance.max(node.importance);
                entry.seen = entry.seen.max(node.seen);
                entry.last_seen_unix = entry.last_seen_unix.max(node.last_seen_unix);
            }
            // Edges/transitions: union; shared links averaged so
            // neither home's childhood shouts over the other.
            for (key, w) in &incoming.edges {
                match brain.edges.get_mut(key) {
                    Some(existing) => *existing = (*existing + *w) / 2.0,
                    None => {
                        brain.edges.insert(key.clone(), *w);
                    }
                }
            }
            for (key, w) in &incoming.transitions {
                match brain.transitions.get_mut(key) {
                    Some(existing) => *existing = (*existing + *w) / 2.0,
                    None => {
                        brain.transitions.insert(key.clone(), *w);
                    }
                }
            }
            for (key, n) in &incoming.pair_counts {
                let entry = brain.pair_counts.entry(key.clone()).or_insert(0);
                *entry = (*entry).max(*n);
            }
            for (name, parts) in &incoming.compounds {
                brain.compounds.entry(name.clone()).or_insert_with(|| parts.clone());
            }
            // Episodes: union, deduped, time-ordered, capped.
            for ep in &incoming.episodes {
                if !brain.episodes.iter().any(|e| {
                    e.unix == ep.unix && e.source == ep.source && e.chunks == ep.chunks
                }) {
                    brain.episodes.push(ep.clone());
                }
            }
            brain.episodes.sort_by_key(|e| e.unix);
            if brain.episodes.len() > 200 {
                let excess = brain.episodes.len() - 200;
                brain.episodes.drain(..excess);
            }
            for src_name in &incoming.sources {
                if !brain.sources.contains(src_name) {
                    brain.sources.push(src_name.clone());
                }
            }
            brain.mood = (brain.mood + incoming.mood) / 2.0;
            brain.curiosity = brain.curiosity.max(incoming.curiosity);
            brain.exchanges = brain.exchanges.max(incoming.exchanges);
            brain.episodes.push(crate::brain::Episode {
                unix: now_unix(),
                source: "sync".to_string(),
                chunks: vec!["sync".to_string(), "merge".to_string()],
            });
            store.save(&brain)?;
            Ok(SyncReport {
                mode,
                conflict_warning: warning,
                merged_associations: brain.association_count().saturating_sub(assoc_before),
                merged_episodes: brain.episodes.len().saturating_sub(episodes_before),
                backup_dir: Some(backup),
                device_id: manifest.device_id,
                exported_unix: manifest.exported_unix,
            })
        }
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::chunk;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qumi-neurons-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn taught_store(tag: &str) -> (Store, PathBuf) {
        let dir = temp_dir(tag);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        for _ in 0..5 {
            brain.learn(&chunk("the cat sleeps"));
            brain.learn(&chunk("apple is red"));
        }
        brain.learn(&chunk("yes good"));
        store.save(&brain).unwrap();
        (store, dir)
    }

    #[test]
    fn export_import_round_trip_recalls_same() {
        let (store, dir) = taught_store("roundtrip");
        let dest = dir.join("qumi.neurons");
        let report = export(&store, &dest, false).unwrap();
        assert_eq!(report.files, 6, "all her files bundled");
        assert!(dest.exists());

        // Fresh home: she has never lived there.
        let fresh = Store::new(dir.join("fresh"));
        assert!(!fresh.is_born());
        let imported = import(&fresh, &dest, false).unwrap();
        assert_eq!(imported.files, 6);
        assert!(imported.backup_dir.is_none());

        // Restart in the fresh home: same completions from memory alone.
        let mut reborn = fresh.load().unwrap();
        let out = reborn.generate(&chunk("the cat"), 4, |_| {});
        assert_eq!(out.first().map(|s| s.as_str()), Some("sleeps"), "{out:?}");
        let out = reborn.generate(&chunk("apple is"), 4, |_| {});
        assert_eq!(out.first().map(|s| s.as_str()), Some("red"), "{out:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_contents_are_recorded() {
        let (store, dir) = taught_store("manifest");
        let dest = dir.join("qumi.neurons");
        export(&store, &dest, false).unwrap();
        let data = fs::read(&dest).unwrap();
        let (manifest, payloads) = parse(&data).unwrap();
        assert_eq!(manifest.format, FORMAT_VERSION);
        assert_eq!(manifest.qq_version, env!("CARGO_PKG_VERSION"));
        assert!(manifest.exported_unix > 0);
        let names: Vec<&str> = manifest.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, HER_FILES.to_vec());
        for (entry, (name, bytes)) in manifest.entries.iter().zip(&payloads) {
            assert_eq!(&entry.name, name);
            assert_eq!(entry.len, bytes.len() as u64);
            assert_eq!(entry.checksum, fnv1a64(bytes));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn checklist_is_read_only_and_names_what_stays_home() {
        let (store, dir) = taught_store("checklist");
        // Diary + a QBit-ish folder live in her home but never export.
        fs::write(store.dir.join("diary.txt"), "dear diary\n").unwrap();
        fs::create_dir_all(store.dir.join("qbits")).unwrap();
        let before: Vec<Vec<u8>> = HER_FILES
            .iter()
            .map(|name| fs::read(store.dir.join(name)).unwrap())
            .collect();

        let dest = dir.join("qumi.neurons");
        let text = checklist(&store, &dest).unwrap();
        assert!(text.contains("nothing exported, nothing changed"), "{text}");
        assert!(text.contains("would include: 6 file(s)"), "{text}");
        for name in HER_FILES {
            assert!(text.contains(name), "{name} missing from:\n{text}");
        }
        assert!(text.contains("missing: none"), "{text}");
        assert!(text.contains("device_id="), "{text}");
        assert!(text.contains("episode_count="), "{text}");
        assert!(text.contains("stays home"), "{text}");
        assert!(text.contains("diary.txt"), "{text}");
        assert!(text.contains("qbits/"), "{text}");
        assert!(text.contains("does not exist yet"), "{text}");
        assert!(text.contains("NOT encrypted"), "{text}");
        assert!(!dest.exists(), "checklist must not create the export");

        // Existing destination is honestly flagged as refuse-without-force.
        fs::write(&dest, b"old").unwrap();
        let text = checklist(&store, &dest).unwrap();
        assert!(text.contains("refuse without --force"), "{text}");

        // Her live files are byte-identical afterwards.
        for (name, bytes) in HER_FILES.iter().zip(&before) {
            assert_eq!(&fs::read(store.dir.join(name)).unwrap(), bytes, "{name}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_payload_is_refused() {
        let (store, dir) = taught_store("corrupt");
        let dest = dir.join("qumi.neurons");
        export(&store, &dest, false).unwrap();
        let mut data = fs::read(&dest).unwrap();
        // Flip a byte in the last payload.
        let last = data.len() - 1;
        data[last] ^= 0xFF;
        fs::write(&dest, &data).unwrap();

        let fresh = Store::new(dir.join("fresh"));
        let err = import(&fresh, &dest, false).unwrap_err();
        assert!(err.to_string().contains("checksum"), "{err}");
        assert!(!fresh.is_born(), "corrupt import must not half-restore her");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_manifest_is_refused() {
        let (store, dir) = taught_store("badmanifest");
        let dest = dir.join("qumi.neurons");
        export(&store, &dest, false).unwrap();
        let mut data = fs::read(&dest).unwrap();
        // Tamper with a manifest byte (inside exported_unix line).
        let pos = find_subslice(&data, b"exported_unix=").unwrap() + 14;
        data[pos] = if data[pos] == b'9' { b'8' } else { b'9' };
        fs::write(&dest, &data).unwrap();
        let fresh = Store::new(dir.join("fresh"));
        let err = import(&fresh, &dest, false).unwrap_err();
        assert!(err.to_string().contains("manifest checksum"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_refuses_overwrite_without_force() {
        let (store, dir) = taught_store("overwrite");
        let dest = dir.join("qumi.neurons");
        export(&store, &dest, false).unwrap();
        let err = export(&store, &dest, false).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::AlreadyExists);
        export(&store, &dest, true).unwrap(); // --force allows it
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_verifies_without_touching_live_brain() {
        let (store, dir) = taught_store("preview");
        let dest = dir.join("qumi.neurons");
        export(&store, &dest, false).unwrap();
        let before = fs::read(store.dir.join(".qumi")).unwrap();
        let text = preview(&store, &dest).unwrap();
        assert!(text.contains("preview only"), "{text}");
        assert!(text.contains("checksums OK"), "{text}");
        assert!(text.contains(".qumi"), "{text}");
        assert!(text.contains("already lives here"), "{text}");
        assert_eq!(fs::read(store.dir.join(".qumi")).unwrap(), before,
            "preview must not touch her live brain");
        // Fresh home preview says so; corrupt file is refused, not previewed.
        let fresh = Store::new(dir.join("fresh"));
        assert!(preview(&fresh, &dest).unwrap().contains("none here yet"));
        assert!(!fresh.is_born(), "preview must not create a Qumi");
        let mut data = fs::read(&dest).unwrap();
        let last = data.len() - 1;
        data[last] ^= 0xFF;
        fs::write(&dest, &data).unwrap();
        assert!(preview(&store, &dest).is_err(), "corrupt backup must fail preview");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_refuses_over_existing_qumi_and_backs_up_with_force() {
        let (store, dir) = taught_store("importguard");
        let dest = dir.join("qumi.neurons");
        export(&store, &dest, false).unwrap();

        // Another Qumi already lives in the target home.
        let other = Store::new(dir.join("other"));
        other.setup().unwrap();
        let err = import(&other, &dest, false).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::AlreadyExists);

        let report = import(&other, &dest, true).unwrap();
        let backup = report.backup_dir.expect("force import backs up first");
        assert!(backup.join(".qumi").exists(), "backup holds her old files");
        let mut reborn = other.load().unwrap();
        let out = reborn.generate(&chunk("apple is"), 4, |_| {});
        assert_eq!(out.first().map(|s| s.as_str()), Some("red"), "{out:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_path_rules() {
        assert_eq!(export_path(None), PathBuf::from("qumi.neurons"));
        assert_eq!(
            export_path(Some("my-qumi")),
            PathBuf::from("my-qumi.neurons")
        );
        assert_eq!(
            export_path(Some("my-qumi.neurons")),
            PathBuf::from("my-qumi.neurons")
        );
        let dir = temp_dir("pathdir");
        assert_eq!(
            export_path(Some(dir.to_str().unwrap())),
            dir.join("qumi.neurons")
        );
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn sync_merge_unions_and_warns_on_conflict() {
        // Phone Qumi knows cat; PC Qumi knows dog. Merge keeps both.
        let (phone, dir) = taught_store("syncphone");
        phone.config_set("device_id", "phone-1").unwrap();
        let dest = dir.join("phone.neurons");
        export(&phone, &dest, false).unwrap();
        let (manifest, _) = parse(&fs::read(&dest).unwrap()).unwrap();
        assert_eq!(manifest.device_id, "phone-1");
        assert!(manifest.episode_count > 0);
        assert_eq!(manifest.brain_version, env!("CARGO_PKG_VERSION"));

        let pc = Store::new(dir.join("pc"));
        pc.setup().unwrap();
        pc.config_set("device_id", "pc-1").unwrap();
        let mut pc_brain = pc.load().unwrap();
        for _ in 0..5 {
            pc_brain.learn(&chunk("the dog runs"));
        }
        pc.save(&pc_brain).unwrap();

        // Different device = conflict warning, merge still explicit.
        let warning = sync_conflict(&pc, &manifest);
        assert!(warning.is_some(), "diverged homes should warn");
        let report = sync_import(&pc, &dest, SyncMode::Merge).unwrap();
        assert!(report.backup_dir.is_some(), "backup first, always");
        let mut merged = pc.load().unwrap();
        let out = merged.generate(&chunk("the cat"), 3, |_| {});
        assert_eq!(out.first().map(|s| s.as_str()), Some("sleeps"), "phone memory merged: {out:?}");
        let out = merged.generate(&chunk("the dog"), 3, |_| {});
        assert_eq!(out.first().map(|s| s.as_str()), Some("runs"), "pc memory kept: {out:?}");
        let _ = fs::remove_dir_all(&dir);
    }

}

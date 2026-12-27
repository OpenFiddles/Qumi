//! libqq-env actual install: download (curl/wget subprocess, https,
//! official-mirror allowlist, no redirect following), SHA-256 verify,
//! safe unpack. Plus bundled-tools detection and display status.
//!
//! Safety rules, enforced in code:
//! - gate first (installer enabled + user confirmed exact URL);
//! - downloader is argv, never a shell; `--proto =https`, no `-L`, so a
//!   redirect body fails the checksum instead of being followed anywhere;
//! - checksum file comes from the same official host; mismatch = delete
//!   and refuse, nothing unpacked;
//! - archive entries are listed before extraction; absolute paths, `..`,
//!   and extraction through an earlier symlink are rejected (leaf
//!   symlinks a minirootfs needs are kept, never followed host-side);
//! - extraction goes to a staging dir, then an atomic rename.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{env_install_gate, env_plan, sha256_hex, verify_sha256, Config, EnvDistro, EnvPlan, ToolsChoice};

fn which(tool: &str) -> Option<PathBuf> {
    if tool.contains('/') {
        let p = PathBuf::from(tool);
        return if p.is_file() { Some(p) } else { None };
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(tool);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Download `url` to bytes via curl, else wget. https only, no redirects,
/// bounded time/size. Returns an honest error when neither tool exists.
pub fn download_https(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") {
        return Err("refusing non-https download".into());
    }
    let tmp = std::env::temp_dir().join(format!("qq-env-dl-{}-{}", std::process::id(), url.len()));
    let result = (|| {
        if let Some(curl) = which("curl") {
            let out = Command::new(curl)
                .args([
                    "--fail", "--silent", "--show-error",
                    "--proto", "=https", "--max-time", "300",
                    "--max-filesize", &max_bytes.to_string(),
                    "-o",
                ])
                .arg(&tmp)
                .arg(url)
                .output()
                .map_err(|e| format!("curl failed to run: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "curl download failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
        } else if let Some(wget) = which("wget") {
            let out = Command::new(wget)
                .args(["--https-only", "--max-redirect=0", "--timeout=300", "-O"])
                .arg(&tmp)
                .arg(url)
                .output()
                .map_err(|e| format!("wget failed to run: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "wget download failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
        } else {
            return Err(
                "no curl or wget on this host — std Rust has no TLS, so the \
                 env download needs one of them (Termux: pkg install curl)"
                    .into(),
            );
        }
        let bytes = fs::read(&tmp).map_err(|e| format!("download unreadable: {e}"))?;
        if bytes.len() > max_bytes {
            return Err("download larger than allowed".into());
        }
        Ok(bytes)
    })();
    let _ = fs::remove_file(&tmp);
    result
}

/// Validate a `tar -tvzf` listing. Rejects absolute/`..` entry names and
/// any entry that would be extracted *through* an earlier symlink (the
/// classic tar escape). Leaf symlinks themselves are allowed — a real
/// minirootfs needs them (bin/sh -> busybox, etc/mtab -> /proc/...) and
/// they are only ever resolved inside the env root, never followed by
/// host-side code here.
pub fn check_tar_listing(listing: &str) -> Result<usize, String> {
    let mut count = 0;
    let mut symlink_paths: Vec<String> = Vec::new();
    for line in listing.lines() {
        let Some(mode) = line.split_whitespace().next() else { continue };
        let kind = mode.chars().next().unwrap_or('-');
        // Name is the last token before an optional " -> target".
        let (name_part, _target) = match line.split_once(" -> ") {
            Some((a, b)) => (a, Some(b.trim())),
            None => match line.split_once(" link to ") {
                Some((a, b)) => (a, Some(b.trim())),
                None => (line, None),
            },
        };
        let name = name_part.split_whitespace().last().unwrap_or("");
        let clean = name.trim_start_matches("./");
        if clean.starts_with('/') || clean.split('/').any(|c| c == "..") {
            return Err(format!("archive entry escapes destination: {name}"));
        }
        for link in &symlink_paths {
            if clean.starts_with(&format!("{link}/")) {
                return Err(format!(
                    "archive entry {clean} extracts through symlink {link}, refusing"
                ));
            }
        }
        if kind == 'l' || kind == 'h' {
            symlink_paths.push(clean.trim_end_matches('/').to_string());
        }
        count += 1;
    }
    if count == 0 {
        return Err("archive is empty".into());
    }
    Ok(count)
}

/// Verify + safely unpack a .tar.gz archive into `dest` (must not exist
/// or be empty). Split from downloading so tests can prove the safety
/// path with a local fixture and no network.
pub fn install_archive(bytes: &[u8], expected_sha256: &str, dest: &Path) -> Result<usize, String> {
    if !verify_sha256(bytes, expected_sha256) {
        return Err(format!(
            "SHA-256 mismatch (got {}), refusing to unpack",
            sha256_hex(bytes)
        ));
    }
    let tar = which("tar").ok_or("no tar on this host to unpack the env")?;
    let staging = dest.with_extension("staging");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let archive = staging.join("env.tar.gz");
    let cleanup = |staging: &Path| {
        let _ = fs::remove_dir_all(staging);
    };
    if let Err(e) = fs::write(&archive, bytes) {
        cleanup(&staging);
        return Err(e.to_string());
    }
    let listing = Command::new(&tar)
        .args(["-tvzf"])
        .arg(&archive)
        .output()
        .map_err(|e| format!("tar list failed: {e}"))?;
    if !listing.status.success() {
        cleanup(&staging);
        return Err("archive is not a readable .tar.gz".into());
    }
    let entries = match check_tar_listing(&String::from_utf8_lossy(&listing.stdout)) {
        Ok(n) => n,
        Err(e) => {
            cleanup(&staging);
            return Err(e);
        }
    };
    let rootfs = staging.join("rootfs");
    fs::create_dir_all(&rootfs).map_err(|e| e.to_string())?;
    let out = Command::new(&tar)
        .args(["-xzf"])
        .arg(&archive)
        .arg("-C")
        .arg(&rootfs)
        .output()
        .map_err(|e| format!("tar extract failed: {e}"))?;
    if !out.status.success() {
        cleanup(&staging);
        return Err(format!(
            "tar extract failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    // Post-check: walk without following symlinks; every real file/dir
    // must canonicalize inside rootfs. Leaf symlinks (absolute or not)
    // stay as-is for the env root and are never followed host-side.
    fn walk(dir: &Path, root_canon: &Path) -> Result<(), String> {
        for e in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            let md = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            if md.file_type().is_symlink() {
                continue;
            }
            if let Ok(canon) = p.canonicalize() {
                if !canon.starts_with(root_canon) {
                    return Err(format!("extracted path escapes env: {}", p.display()));
                }
            }
            if md.is_dir() {
                walk(&p, root_canon)?;
            }
        }
        Ok(())
    }
    let root_canon = rootfs.canonicalize().unwrap_or_else(|_| rootfs.clone());
    if let Err(e) = walk(&rootfs, &root_canon) {
        cleanup(&staging);
        return Err(e);
    }
    let _ = fs::remove_file(&archive);
    if dest.exists() {
        // Only replace an empty dest; never delete an existing env here.
        let empty = fs::read_dir(dest).map(|mut d| d.next().is_none()).unwrap_or(false);
        if !empty {
            cleanup(&staging);
            return Err(format!("{} already exists and is not empty", dest.display()));
        }
        let _ = fs::remove_dir(dest);
    }
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::rename(&rootfs, dest).map_err(|e| format!("install rename failed: {e}"))?;
    cleanup(&staging);
    Ok(entries)
}

#[derive(Debug)]
pub struct EnvInstallReport {
    pub plan: EnvPlan,
    pub bytes: usize,
    pub sha256: String,
    pub entries: usize,
    pub dest: PathBuf,
}

/// Full flow: gate -> plan -> download archive + checksum from the
/// official mirror -> verify -> safe unpack. TinyCore is refused here:
/// upstream publishes MD5 only, and this installer requires SHA-256.
pub fn install_env(
    config: &Config,
    distro: EnvDistro,
    arch: &str,
    version: &str,
    user_confirmed: bool,
) -> Result<EnvInstallReport, String> {
    env_install_gate(config, user_confirmed)?;
    if distro == EnvDistro::TinyCore {
        return Err(
            "TinyCore publishes MD5 only upstream; this installer requires \
             SHA-256, so it installs Alpine. The TinyCore plan stays \
             available for manual, eyes-open installs."
                .into(),
        );
    }
    let plan = env_plan(distro, arch, version)?;
    let checksum_text = download_https(&plan.checksum_url, 64 * 1024)?;
    let expected = String::from_utf8_lossy(&checksum_text)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();
    if expected.len() != 64 {
        return Err("mirror checksum file did not contain a SHA-256".into());
    }
    let bytes = download_https(&plan.url, 512 * 1024 * 1024)?;
    let dest = config
        .data_dir
        .join("env")
        .join(format!("alpine-{version}-{arch}"));
    let entries = install_archive(&bytes, &expected, &dest)?;
    Ok(EnvInstallReport {
        sha256: sha256_hex(&bytes),
        bytes: bytes.len(),
        plan,
        entries,
        dest,
    })
}

pub fn env_status(config: &Config) -> String {
    let env_root = config.data_dir.join("env");
    let mut installed = Vec::new();
    if let Ok(entries) = fs::read_dir(&env_root) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                installed.push(e.file_name().to_string_lossy().into_owned());
            }
        }
    }
    installed.sort();
    let display = std::env::var("DISPLAY").unwrap_or_default();
    let wayland = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    format!(
        "{{\"installer_enabled\":{},\"installed\":[{}],\"env_dir\":\"{}\",\
         \"display\":{{\"DISPLAY\":\"{}\",\"WAYLAND_DISPLAY\":\"{}\",\
         \"instructions\":\"The env has no display by magic. Desktop: share the host X11/Wayland socket + authority only if you choose (off by default). Android/Termux: install Termux:X11 or a VNC server app yourself and point DISPLAY at it (e.g. DISPLAY=:0 with Termux:X11 running, or a VNC viewer for :5901). The dashboard page itself needs no display.\"}}}}",
        config.env_installer_enabled,
        installed
            .iter()
            .map(|n| format!("\"{}\"", crate::json_escape(n)))
            .collect::<Vec<_>>()
            .join(","),
        crate::json_escape(&env_root.to_string_lossy()),
        crate::json_escape(&display),
        crate::json_escape(&wayland),
    )
}

// ------------------------------------------------------- tools detection

#[derive(Debug)]
pub struct ToolInfo {
    pub name: &'static str,
    pub resolved: String,
    pub found: bool,
    pub version: String,
}

fn tool_version(path: &Path, args: &[&str]) -> String {
    match Command::new(path).args(args).output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let err = String::from_utf8_lossy(&out.stderr);
            let first = text.lines().next().or_else(|| err.lines().next()).unwrap_or("");
            first.trim().chars().take(120).collect()
        }
        Err(_) => String::new(),
    }
}

/// Detect ffmpeg/node/browser under the user's tools choice. Browser
/// candidates are the usual desktop names; under Termux the browser is
/// the Android browser (labelled, not a path we can exec).
pub fn detect_tools(choice: ToolsChoice) -> Vec<ToolInfo> {
    let mut out = Vec::new();
    for (name, ver_args) in [("ffmpeg", &["-version"][..]), ("node", &["--version"][..])] {
        let resolved = choice.tool_path(name);
        let found_path = match choice {
            ToolsChoice::System => which(name),
            _ => {
                let p = PathBuf::from(&resolved);
                if p.is_file() { Some(p) } else { None }
            }
        };
        out.push(ToolInfo {
            name,
            version: found_path.as_deref().map(|p| tool_version(p, ver_args)).unwrap_or_default(),
            found: found_path.is_some(),
            resolved: found_path
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or(resolved),
        });
    }
    let (resolved, found, version) = match choice {
        ToolsChoice::Termux => (
            "Android browser (via intent; not exec-able from Termux)".to_string(),
            true,
            String::new(),
        ),
        ToolsChoice::Bundled => {
            let p = PathBuf::from(choice.tool_path("browser"));
            (p.to_string_lossy().into_owned(), p.is_file(), String::new())
        }
        ToolsChoice::System => {
            let candidates = [
                "firefox", "chromium", "chromium-browser", "google-chrome",
                "microsoft-edge", "brave", "xdg-open", "open",
            ];
            match candidates.iter().find_map(|c| which(c)) {
                Some(p) => (p.to_string_lossy().into_owned(), true, String::new()),
                None => ("(none of firefox/chromium/chrome/edge/brave on PATH)".into(), false, String::new()),
            }
        }
    };
    out.push(ToolInfo { name: "browser", resolved, found, version });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tar_listing_safety() {
        let good = "-rw-r--r-- root/root 12 2026-01-01 00:00 etc/hostname\ndrwxr-xr-x root/root 0 2026-01-01 00:00 etc/\n";
        assert_eq!(check_tar_listing(good).unwrap(), 2);
        // Leaf symlinks are fine (real minirootfs needs them)...
        assert!(check_tar_listing("lrwxrwxrwx root/root 0 2026-01-01 00:00 bin/sh -> busybox\n").is_ok());
        // ...but extracting through one is the escape we refuse.
        assert!(check_tar_listing("lrwxrwxrwx root/root 0 2026-01-01 00:00 etc -> /tmp\n-rw-r--r-- root/root 1 2026-01-01 00:00 etc/evil\n").is_err());
        assert!(check_tar_listing("-rw-r--r-- root/root 1 2026-01-01 00:00 ../evil\n").is_err());
        assert!(check_tar_listing("-rw-r--r-- root/root 1 2026-01-01 00:00 /etc/passwd\n").is_err());
    }

    #[test]
    fn install_archive_verifies_and_unpacks_local_fixture() {
        if which("tar").is_none() {
            return; // host without tar: install path honestly errors
        }
        let base = crate::tests::test_tmp_root().join(format!("qq-env-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("src");
        fs::create_dir_all(src.join("etc")).unwrap();
        fs::write(src.join("etc/hostname"), "qumi-env\n").unwrap();
        let archive = base.join("rootfs.tar.gz");
        let out = Command::new("tar")
            .args(["-czf"])
            .arg(&archive)
            .arg("-C")
            .arg(&src)
            .arg(".")
            .output()
            .unwrap();
        assert!(out.status.success());
        let bytes = fs::read(&archive).unwrap();
        let sha = sha256_hex(&bytes);
        // Wrong checksum refuses before unpacking anything.
        let dest = base.join("env");
        assert!(install_archive(&bytes, &"0".repeat(64), &dest).is_err());
        assert!(!dest.exists());
        let entries = install_archive(&bytes, &sha, &dest).unwrap();
        assert!(entries >= 2);
        assert_eq!(fs::read_to_string(dest.join("etc/hostname")).unwrap(), "qumi-env\n");
        // Second install over a non-empty env refuses.
        assert!(install_archive(&bytes, &sha, &dest).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn download_refuses_http() {
        assert!(download_https("http://dl-cdn.alpinelinux.org/x", 1024).is_err());
    }

    #[test]
    fn tools_detection_shape() {
        let tools = detect_tools(ToolsChoice::System);
        assert_eq!(tools.len(), 3);
        assert_eq!(tools[2].name, "browser");
        let termux = detect_tools(ToolsChoice::Termux);
        assert!(termux[0].resolved.contains("com.termux") || termux[0].found);
    }
}

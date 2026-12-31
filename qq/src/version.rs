//! `qq version [--facts]` — paste-able support facts.
//!
//! Read-only and privacy-first: printing this births, loads, teaches,
//! and saves nothing. `--facts` shows only version/format/platform
//! facts plus the *kind* of data home in use — never the actual
//! path, never a device identifier, and never any brain contents —
//! so Alyshia can paste it when asking for help without leaking
//! where Qumi lives or what she has learned.

/// One-line version, e.g. `qq 0.6.1`.
pub fn version_line() -> String {
    format!("qq {}", env!("CARGO_PKG_VERSION"))
}

/// GitHub releases API URL for the newest published Qumi release.
pub const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/OpenFiddles/Qumi/releases/latest";

/// How the newest release tag compares to the installed build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateState {
    Newer,
    Same,
    Older,
}


/// Parse `0.6.1` or `v0.6.1` into numeric parts. A suffix like
/// `-beta` or `+build` is ignored; a tag with no numbers is refused.
fn parse_version_numbers(text: &str) -> Option<Vec<u64>> {
    let s = text.trim();
    let s = s.strip_prefix('v').or_else(|| s.strip_prefix('V')).unwrap_or(s);
    let core = s.split(['-', '+']).next().unwrap_or(s);
    if core.is_empty() {
        return None;
    }
    let mut nums = Vec::new();
    for part in core.split('.') {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        nums.push(part.parse::<u64>().ok()?);
    }
    Some(nums)
}

/// Compare the installed version to a release tag.
pub fn compare_versions(installed: &str, newest_tag: &str) -> Result<UpdateState, String> {
    let have = parse_version_numbers(installed)
        .ok_or_else(|| format!("installed version {installed:?} is not a version number"))?;
    let newest = parse_version_numbers(newest_tag)
        .ok_or_else(|| format!("newest release tag {newest_tag:?} is not a version number"))?;
    let len = have.len().max(newest.len());
    for i in 0..len {
        let a = have.get(i).copied().unwrap_or(0);
        let b = newest.get(i).copied().unwrap_or(0);
        if b > a {
            return Ok(UpdateState::Newer);
        }
        if b < a {
            return Ok(UpdateState::Older);
        }
    }
    Ok(UpdateState::Same)
}

/// Read one string field from the small JSON reply (no JSON crate).
fn json_string_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search = json;
    loop {
        let pos = search.find(&needle)?;
        let after = &search[pos + needle.len()..];
        let rest = after.trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start();
            if let Some(mut chars) = rest.strip_prefix('"').map(|s| s.chars()) {
                let mut out = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => return Some(out),
                        '\\' => match chars.next() {
                            Some('n') => out.push('\n'),
                            Some('t') => out.push('\t'),
                            Some('r') => out.push('\r'),
                            Some('u') => {
                                for _ in 0..4 {
                                    chars.next();
                                }
                                out.push('?');
                            }
                            Some(other) => out.push(other),
                            None => return None,
                        },
                        other => out.push(other),
                    }
                }
                return None;
            }
        }
        search = after;
    }
}

/// Pull the release tag out of a GitHub `releases/latest` reply.
pub fn parse_release_tag(json: &str) -> Result<String, String> {
    if let Some(tag) = json_string_field(json, "tag_name") {
        let tag = tag.trim().to_string();
        if !tag.is_empty() {
            return Ok(tag);
        }
    }
    if let Some(message) = json_string_field(json, "message") {
        return Err(format!("GitHub says: {message}"));
    }
    Err("GitHub reply had no release tag".to_string())
}

/// One plain line for `qq update-check`.
pub fn format_line(installed: &str, newest_tag: &str) -> Result<String, String> {
    let newest = newest_tag.trim();
    let state = compare_versions(installed, newest)?;
    let tail = match state {
        UpdateState::Newer => "a newer build is out (not installed; pull it from GitHub Releases)",
        UpdateState::Same => "same as installed",
        UpdateState::Older => "older than installed",
    };
    Ok(format!(
        "Qumi update check: installed {installed}, newest release {newest}: {tail}"
    ))
}

/// Quiet-mode line: None when installed is current or newer than the
/// newest release, Some(one line) only when a newer build is out.
pub fn quiet_line(installed: &str, newest_tag: &str) -> Result<Option<String>, String> {
    let newest = newest_tag.trim();
    match compare_versions(installed, newest)? {
        UpdateState::Newer => Ok(Some(format!(
            "Qumi update available: installed {installed}, newest release {newest} (newer build is out; not installed)"
        ))),
        UpdateState::Same | UpdateState::Older => Ok(None),
    }
}

/// Real network call: one short HTTPS GET to the GitHub releases API.
/// No install, no download, no file write. Honest error otherwise.
pub fn latest_release_json() -> Result<String, String> {
    let (status, body) = crate::scrape::get_text_once(RELEASES_LATEST_URL)?;
    if status == 404 {
        return Err("GitHub says this repository has no published release yet (HTTP 404)".into());
    }
    if status != 200 {
        return Err(format!("GitHub says no (HTTP {status})"));
    }
    Ok(body)
}

/// Read one unsigned integer field from the small JSON reply.
fn json_u64_field(json: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let after = &json[pos + needle.len()..];
    let rest = after.trim_start().strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// One asset file of a GitHub release (name + download URL + size).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    /// Asset size in bytes when GitHub reports it; None = not known.
    pub size: Option<u64>,
}

/// Parsed GitHub release: tag plus its assets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub assets: Vec<ReleaseAsset>,
}

impl ReleaseInfo {
    /// The APK to download: `qumi-debug.apk` when present, else the
    /// first asset ending in `.apk`. None means the release has no APK.
    pub fn apk(&self) -> Option<&ReleaseAsset> {
        if let Some(exact) = self
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("qumi-debug.apk"))
        {
            return Some(exact);
        }
        self.assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".apk"))
    }

    /// The release's SHA256SUMS asset, when it has one.
    pub fn sums(&self) -> Option<&ReleaseAsset> {
        self.assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS"))
    }

    /// Model files Qumi can download from the release (`.gguf` assets).
    pub fn models(&self) -> Vec<&ReleaseAsset> {
        self.assets
            .iter()
            .filter(|a| a.name.to_ascii_lowercase().ends_with(".gguf"))
            .collect()
    }
}

/// Grab the `"assets": [ ... ]` objects from the release JSON. Small
/// hand scanner (no JSON crate), string- and escape-aware so braces
/// inside URLs or descriptions do not end an object early.
fn parse_assets(json: &str) -> Vec<ReleaseAsset> {
    let key = "\"assets\"";
    let Some(pos) = json.find(key) else {
        return Vec::new();
    };
    let bytes = json.as_bytes();
    let mut i = pos + key.len();
    while i < bytes.len() && bytes[i] != b'[' {
        if bytes[i] == b':' || bytes[i].is_ascii_whitespace() {
            i += 1;
        } else {
            return Vec::new();
        }
    }
    if i >= bytes.len() {
        return Vec::new();
    }
    i += 1; // past '['
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut start: Option<usize> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else {
            match b {
                b'"' => in_string = true,
                b'{' => {
                    if depth == 0 {
                        start = Some(i);
                    }
                    depth += 1;
                }
                b'}' => {
                    if depth > 0 {
                        depth -= 1;
                        if depth == 0 {
                            if let Some(s) = start.take() {
                                let obj = &json[s..=i];
                                let name = json_string_field(obj, "name");
                                let url = json_string_field(obj, "browser_download_url");
                                if let (Some(name), Some(url)) = (name, url) {
                                    let size = json_u64_field(obj, "size");
                                    out.push(ReleaseAsset { name, url, size });
                                }
                            }
                        }
                    }
                }
                b']' if depth == 0 => break,
                _ => {}
            }
        }
        i += 1;
    }
    out
}

/// Parse a GitHub `releases/latest` reply into tag + assets.
pub fn parse_release_info(json: &str) -> Result<ReleaseInfo, String> {
    let tag = parse_release_tag(json)?;
    Ok(ReleaseInfo {
        tag,
        assets: parse_assets(json),
    })
}

/// Find the SHA-256 for `filename` in a `SHA256SUMS` file (`hash`, then
/// two spaces and name, or ` *name` for binary mode). None if absent.
pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = match parts.next() {
            Some(n) => n,
            None => continue,
        };
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let name = name.strip_prefix('*').unwrap_or(name);
        let base = name.rsplit('/').next().unwrap_or(name);
        if base == filename {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Honest state of one update check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateKind {
    Newer,
    Same,
    Older,
    NoRelease,
    GithubNo,
    NoNetwork,
    NoApk,
}

impl UpdateKind {
    pub fn code(self) -> &'static str {
        match self {
            UpdateKind::Newer => "newer",
            UpdateKind::Same => "same",
            UpdateKind::Older => "older",
            UpdateKind::NoRelease => "no_release",
            UpdateKind::GithubNo => "github_no",
            UpdateKind::NoNetwork => "no_network",
            UpdateKind::NoApk => "no_apk",
        }
    }
}

/// Everything the Android update card needs from one check. Read-only:
/// no file is written and no brain/diary data is read or changed.
#[derive(Debug, Clone)]
pub struct UpdateReport {
    pub installed: String,
    pub kind: UpdateKind,
    pub line: String,
    pub newest: Option<String>,
    pub apk_name: Option<String>,
    pub apk_url: Option<String>,
    pub sums_url: Option<String>,
    pub apk_sha256: Option<String>,
    pub checksum_note: String,
}

/// Only OpenFiddles/Qumi release asset links may be fetched for local
/// checksum data (never an arbitrary URL from a reply).
pub fn is_release_asset_url(url: &str) -> bool {
    url.starts_with("https://github.com/OpenFiddles/Qumi/releases/download/")
}

/// Fetch a small text release asset (SHA256SUMS) from GitHub. Honest
/// error otherwise; no file write.
pub fn fetch_release_asset_text(url: &str) -> Result<String, String> {
    if !is_release_asset_url(url) {
        return Err("asset link is not an OpenFiddles/Qumi GitHub release link".into());
    }
    let (status, body) = crate::scrape::get_text_once(url)?;
    if status != 200 {
        return Err(format!("GitHub replied HTTP {status}"));
    }
    Ok(body)
}

fn failure_report(installed: &str, reason: &str) -> UpdateReport {
    let clean = reason.replace(['\r', '\n'], " ");
    let kind = if clean.contains("no published release yet") {
        UpdateKind::NoRelease
    } else if clean.contains("GitHub says no") {
        UpdateKind::GithubNo
    } else {
        UpdateKind::NoNetwork
    };
    let line = match kind {
        UpdateKind::NoRelease => format!("Qumi update check: could not check — {clean}"),
        UpdateKind::GithubNo => format!("Qumi update check: could not check — {clean}"),
        _ => format!("Qumi update check: could not check — no network: {clean}"),
    };
    UpdateReport {
        installed: installed.to_string(),
        kind,
        line,
        newest: None,
        apk_name: None,
        apk_url: None,
        sums_url: None,
        apk_sha256: None,
        checksum_note: String::new(),
    }
}

/// Build the update report behind two small fetch functions so tests
/// need no network: `fetch` returns the release JSON, `fetch_text`
/// returns a release asset's text (for SHA256SUMS).
pub fn update_report<F, S>(installed: &str, fetch: F, fetch_text: S) -> UpdateReport
where
    F: FnOnce() -> Result<String, String>,
    S: FnOnce(&str) -> Result<String, String>,
{
    let json = match fetch() {
        Ok(j) => j,
        Err(reason) => return failure_report(installed, &reason),
    };
    let info = match parse_release_info(&json) {
        Ok(i) => i,
        Err(reason) => return failure_report(installed, &reason),
    };
    let tag = info.tag.clone();
    let cmp = match compare_versions(installed, &tag) {
        Ok(c) => c,
        Err(reason) => return failure_report(installed, &reason),
    };
    let mut report = UpdateReport {
        installed: installed.to_string(),
        kind: match cmp {
            UpdateState::Newer => UpdateKind::Newer,
            UpdateState::Same => UpdateKind::Same,
            UpdateState::Older => UpdateKind::Older,
        },
        line: format_line(installed, &tag).unwrap_or_else(|e| e),
        newest: Some(tag.clone()),
        apk_name: None,
        apk_url: None,
        sums_url: None,
        apk_sha256: None,
        checksum_note: String::new(),
    };
    if cmp != UpdateState::Newer {
        return report;
    }
    let Some(apk) = info.apk() else {
        report.kind = UpdateKind::NoApk;
        report.line = format!(
            "Qumi update check: installed {installed}, newest release {tag}: the release has no APK file"
        );
        return report;
    };
    report.apk_name = Some(apk.name.clone());
    report.apk_url = Some(apk.url.clone());
    match info.sums() {
        None => {
            report.checksum_note = "SHA256SUMS missing from the release".to_string();
        }
        Some(sums) => {
            report.sums_url = Some(sums.url.clone());
            if !is_release_asset_url(&sums.url) {
                report.checksum_note =
                    "SHA256SUMS link is not an OpenFiddles/Qumi GitHub release link".to_string();
            } else {
                match fetch_text(&sums.url) {
                    Err(reason) => {
                        report.checksum_note = format!(
                            "SHA256SUMS could not be read ({})",
                            reason.replace(['\r', '\n'], " ")
                        );
                    }
                    Ok(text) => match parse_sha256sums(&text, &apk.name) {
                        Some(hash) => {
                            report.apk_sha256 = Some(hash);
                            report.checksum_note = "SHA256SUMS has the APK checksum".to_string();
                        }
                        None => {
                            report.checksum_note =
                                format!("SHA256SUMS has no entry for {}", apk.name);
                        }
                    },
                }
            }
        }
    }
    report
}

/// One published model file Qumi can offer for download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedModel {
    pub name: String,
    pub url: String,
    /// Size in bytes when GitHub reports it; None = not known.
    pub size: Option<u64>,
    /// SHA-256 from the release SHA256SUMS, when present.
    pub sha256: Option<String>,
}

/// Result of looking for model files in the newest release. `kind` is
/// one honest state: ok, no_release, no_models, github_no, no_network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelsReport {
    pub kind: &'static str,
    pub line: String,
    pub release: Option<String>,
    pub models: Vec<PublishedModel>,
}

fn models_failure(reason: &str) -> ModelsReport {
    let clean = reason.replace(['\r', '\n'], " ");
    let kind = if clean.contains("no published release yet") {
        "no_release"
    } else if clean.contains("GitHub says no") {
        "github_no"
    } else {
        "no_network"
    };
    let line = match kind {
        "no_release" => "Qumi models: no model is published yet — GitHub says there is no published release.".to_string(),
        "github_no" => format!("Qumi models: could not check — {clean}"),
        _ => format!("Qumi models: could not check — no network: {clean}"),
    };
    ModelsReport {
        kind,
        line,
        release: None,
        models: Vec::new(),
    }
}

/// Build the published-model report behind two small fetch functions so
/// tests need no network: `fetch` returns the release JSON, `fetch_text`
/// returns a release asset's text (for SHA256SUMS). No download happens
/// here; every URL must be an OpenFiddles/Qumi GitHub release link.
pub fn models_report<F, S>(fetch: F, fetch_text: S) -> ModelsReport
where
    F: FnOnce() -> Result<String, String>,
    S: FnOnce(&str) -> Result<String, String>,
{
    let json = match fetch() {
        Ok(j) => j,
        Err(reason) => return models_failure(&reason),
    };
    let info = match parse_release_info(&json) {
        Ok(i) => i,
        Err(reason) => return models_failure(&reason),
    };
    let tag = info.tag.clone();
    let found: Vec<&ReleaseAsset> = info
        .models()
        .into_iter()
        .filter(|a| is_release_asset_url(&a.url))
        .collect();
    if found.is_empty() {
        return ModelsReport {
            kind: "no_models",
            line: format!("Qumi models: no model is published yet in release {tag}."),
            release: Some(tag),
            models: Vec::new(),
        };
    }
    let sums_url = info
        .sums()
        .map(|s| s.url.clone())
        .filter(|u| is_release_asset_url(u));
    let sums_text = match sums_url {
        Some(url) => fetch_text(&url).ok(),
        None => None,
    };
    let models: Vec<PublishedModel> = found
        .iter()
        .map(|a| PublishedModel {
            name: a.name.clone(),
            url: a.url.clone(),
            size: a.size,
            sha256: sums_text
                .as_deref()
                .and_then(|t| parse_sha256sums(t, &a.name)),
        })
        .collect();
    ModelsReport {
        kind: "ok",
        line: format!(
            "Qumi models: release {tag} has {} model file(s).",
            models.len()
        ),
        release: Some(tag),
        models,
    }
}

/// JSON reply for `GET /api/models` on qq serve: the model files in the
/// newest release, with size (null when not known) and SHA-256 (null
/// when not published). Read-only; no download, no file write.
pub fn models_json<F, S>(fetch: F, fetch_text: S) -> String
where
    F: FnOnce() -> Result<String, String>,
    S: FnOnce(&str) -> Result<String, String>,
{
    let r = models_report(fetch, fetch_text);
    let esc = crate::serve::json_escape;
    let opt_str = |v: &Option<String>| match v {
        Some(s) => format!("\"{}\"", esc(s)),
        None => "null".to_string(),
    };
    let items: Vec<String> = r
        .models
        .iter()
        .map(|m| {
            format!(
                "{{\"name\":\"{}\",\"size\":{},\"url\":\"{}\",\"sha256\":{}}}",
                esc(&m.name),
                match m.size {
                    Some(n) => n.to_string(),
                    None => "null".to_string(),
                },
                esc(&m.url),
                opt_str(&m.sha256)
            )
        })
        .collect();
    format!(
        "{{\"status\":\"{}\",\"line\":\"{}\",\"release\":{},\"models\":[{}]}}",
        r.kind,
        esc(&r.line),
        opt_str(&r.release),
        items.join(",")
    )
}

/// JSON reply for `GET /api/update?installed=<app build>` on qq serve.
/// Reuses the same release parser and version compare as update-check.
pub fn update_json<F, S>(installed: &str, fetch: F, fetch_text: S) -> String
where
    F: FnOnce() -> Result<String, String>,
    S: FnOnce(&str) -> Result<String, String>,
{
    let r = update_report(installed, fetch, fetch_text);
    let esc = crate::serve::json_escape;
    let opt = |v: &Option<String>| match v {
        Some(s) => format!("\"{}\"", esc(s)),
        None => "null".to_string(),
    };
    format!(
        "{{\"installed\":\"{}\",\"status\":\"{}\",\"line\":\"{}\",\"newest\":{},\"apk_name\":{},\"apk_url\":{},\"sums_url\":{},\"apk_sha256\":{},\"checksum_note\":\"{}\"}}",
        esc(&r.installed),
        r.kind.code(),
        esc(&r.line),
        opt(&r.newest),
        opt(&r.apk_name),
        opt(&r.apk_url),
        opt(&r.sums_url),
        opt(&r.apk_sha256),
        esc(&r.checksum_note)
    )
}

/// Full check behind a small fetch function so tests need no network.
/// Returns the line to print, or None for quiet mode when the installed
/// build is current or newer. Never invents a version; failures return
/// one honest "could not check" line.
pub fn check_output<F: FnOnce() -> Result<String, String>>(
    installed: &str,
    quiet: bool,
    fetch: F,
) -> Option<String> {
    let outcome: Result<Option<String>, String> = fetch().and_then(|json| {
        let tag = parse_release_tag(&json)?;
        if quiet {
            quiet_line(installed, &tag)
        } else {
            format_line(installed, &tag).map(Some)
        }
    });
    match outcome {
        Ok(line) => line,
        Err(reason) => Some(format!(
            "Qumi update check: could not check — {}",
            reason.replace(['\r', '\n'], " ")
        )),
    }
}

/// Plain `key=value` support facts. `home_kind` is a description of
/// how the data home was chosen (see main.rs), never the path
/// itself. `born` is existence of her files only; no brain is read.
pub fn facts(home_kind: &str, born: bool) -> String {
    format!(
        "qq_version={}\n\
         neurons_format={}\n\
         platform={}-{}\n\
         data_home_kind={home_kind}\n\
         brain_files_present={}\n\
         android_app_min_sdk=26\n\
         contains=no brain contents, no paths, no device identifiers\n",
        env!("CARGO_PKG_VERSION"),
        crate::neurons::FORMAT_VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        if born { "yes" } else { "no" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_are_pasteable_and_leak_nothing() {
        let out = facts("explicit --data-dir (path not shown)", true);
        assert!(out.contains(&format!("qq_version={}", env!("CARGO_PKG_VERSION"))));
        assert!(out.contains(&format!(
            "neurons_format={}",
            crate::neurons::FORMAT_VERSION
        )));
        assert!(out.contains("data_home_kind=explicit --data-dir (path not shown)"));
        assert!(out.contains("brain_files_present=yes"));
        assert!(out.contains("android_app_min_sdk=26"));
        // Nothing private rides along: no path, no device id.
        assert!(!out.contains("/home/"));
        assert!(!out.contains("device_id"));
        let unborn = facts("default ~/.qumi", false);
        assert!(unborn.contains("brain_files_present=no"));
        assert_eq!(
            version_line(),
            format!("qq {}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn compare_versions_says_newer_same_or_older() {
        assert_eq!(compare_versions("0.6.1", "v0.7.0").unwrap(), UpdateState::Newer);
        assert_eq!(compare_versions("0.6.1", "0.6.1").unwrap(), UpdateState::Same);
        assert_eq!(compare_versions("0.6.1", "v0.6.1").unwrap(), UpdateState::Same);
        assert_eq!(compare_versions("0.6.1", "v0.6.0").unwrap(), UpdateState::Older);
        assert_eq!(compare_versions("0.6.1", "0.6.1-beta").unwrap(), UpdateState::Same);
        assert_eq!(compare_versions("0.10.0", "v0.9.9").unwrap(), UpdateState::Older);
        assert!(compare_versions("0.6.1", "not-a-version").is_err());
    }

    #[test]
    fn parse_release_tag_reads_github_reply_and_refuses_errors() {
        let json = r#"{"url":"https://api.github.com/repos/OpenFiddles/Qumi/releases/1",
            "tag_name": "v0.7.0", "name": "Qumi 0.7.0", "draft": false}"#;
        assert_eq!(parse_release_tag(json).unwrap(), "v0.7.0");
        let not_found = r#"{"message":"Not Found","documentation_url":"https://docs.github.com/rest"}"#;
        assert!(parse_release_tag(not_found).unwrap_err().contains("Not Found"));
        assert!(parse_release_tag("{\"name\":\"no tag\"}").is_err());
        assert!(parse_release_tag("{\"tag_name\":\"\"}").is_err());
        assert!(parse_release_tag("not json").is_err());
    }

    #[test]
    fn format_line_is_one_plain_line_for_each_state() {
        let newer = format_line("0.6.1", "v0.7.0").unwrap();
        assert_eq!(newer.lines().count(), 1);
        assert!(newer.contains("installed 0.6.1"));
        assert!(newer.contains("newest release v0.7.0"));
        assert!(newer.contains("newer build is out"));
        let same = format_line("0.6.1", "v0.6.1").unwrap();
        assert!(same.contains("same as installed"));
        let older = format_line("0.6.1", "v0.5.0").unwrap();
        assert!(older.contains("older than installed"));
    }

    #[test]
    fn quiet_prints_only_when_a_newer_build_is_out() {
        assert!(quiet_line("0.6.1", "v0.6.1").unwrap().is_none());
        assert!(quiet_line("0.6.1", "v0.5.0").unwrap().is_none());
        let line = quiet_line("0.6.1", "v0.7.0").unwrap().unwrap();
        assert_eq!(line.lines().count(), 1);
        assert!(line.contains("newest release v0.7.0"));
    }

    #[test]
    fn check_output_uses_real_json_and_never_invents_a_version() {
        let ok_json = || {
            Ok(r#"{"tag_name":"v0.7.0","draft":false,"prerelease":false}"#.to_string())
        };
        let normal = check_output("0.6.1", false, ok_json).unwrap();
        assert!(normal.contains("v0.7.0"));
        assert!(check_output("0.6.1", true, ok_json).is_some());

        let same_json = || Ok(r#"{"tag_name":"v0.6.1"}"#.to_string());
        assert!(check_output("0.6.1", true, same_json).is_none());
        assert!(check_output("0.6.1", false, same_json).unwrap().contains("same as installed"));

        let down = || Err("connect api.github.com: network unreachable".to_string());
        for quiet in [false, true] {
            let line = check_output("0.6.1", quiet, down).unwrap();
            assert_eq!(line.lines().count(), 1);
            assert!(line.contains("could not check"));
            assert!(line.contains("network unreachable"));
        }

        let bad_json = || Ok(r#"{"message":"Not Found"}"#.to_string());
        let line = check_output("0.6.1", false, bad_json).unwrap();
        assert!(line.contains("could not check"));
        assert!(line.contains("Not Found"));
        assert!(!line.contains("0.7"));

        let bad_tag = || Ok(r#"{"tag_name":"nightly"}"#.to_string());
        let line = check_output("0.6.1", false, bad_tag).unwrap();
        assert!(line.contains("could not check"));
    }

    #[test]
    fn update_check_url_is_the_public_releases_api() {
        assert_eq!(
            RELEASES_LATEST_URL,
            "https://api.github.com/repos/OpenFiddles/Qumi/releases/latest"
        );
    }

    const RELEASE_JSON: &str = r#"{
        "url": "https://api.github.com/repos/OpenFiddles/Qumi/releases/1",
        "tag_name": "v0.9.0",
        "name": "Qumi 0.9.0",
        "draft": false,
        "assets": [
            {"name": "notes.txt", "browser_download_url": "https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/notes.txt"},
            {"name": "qumi-debug.apk", "browser_download_url": "https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/qumi-debug.apk"},
            {"name": "SHA256SUMS", "browser_download_url": "https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/SHA256SUMS"}
        ]
    }"#;

    const APK_HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn parse_release_info_finds_apk_and_sha256sums_assets() {
        let info = parse_release_info(RELEASE_JSON).unwrap();
        assert_eq!(info.tag, "v0.9.0");
        assert_eq!(info.assets.len(), 3);
        assert_eq!(info.apk().unwrap().name, "qumi-debug.apk");
        assert!(info
            .apk()
            .unwrap()
            .url
            .ends_with("/v0.9.0/qumi-debug.apk"));
        assert_eq!(info.sums().unwrap().name, "SHA256SUMS");

        let no_apk = r#"{"tag_name":"v0.9.0","assets":[{"name":"notes.txt","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/notes.txt"}]}"#;
        let info = parse_release_info(no_apk).unwrap();
        assert!(info.apk().is_none());
        assert!(info.sums().is_none());
    }

    #[test]
    fn parse_sha256sums_reads_plain_and_binary_lines() {
        let text = format!(
            "{}  qumi-debug.apk\n{} *other.apk\nnot-a-hash  qumi-debug.apk\n",
            "a".repeat(64),
            APK_HASH
        );
        assert_eq!(
            parse_sha256sums(&text, "qumi-debug.apk").unwrap(),
            "a".repeat(64)
        );
        assert_eq!(
            parse_sha256sums(&text, "other.apk").unwrap(),
            APK_HASH
        );
        assert!(parse_sha256sums(&text, "missing.apk").is_none());
        assert!(parse_sha256sums("", "qumi-debug.apk").is_none());
    }

    #[test]
    fn update_report_has_one_honest_state_for_each_case() {
        // Newer release with APK + SHA256SUMS: checksum is found.
        let r = update_report("0.8.1", || Ok(RELEASE_JSON.to_string()), |_| {
            Ok(format!("{}  qumi-debug.apk\n", APK_HASH))
        });
        assert_eq!(r.kind, UpdateKind::Newer);
        assert_eq!(r.newest.as_deref(), Some("v0.9.0"));
        assert_eq!(r.apk_name.as_deref(), Some("qumi-debug.apk"));
        assert_eq!(r.apk_sha256.as_deref(), Some(APK_HASH));
        assert!(r.line.contains("installed 0.8.1"));
        assert!(r.line.contains("newest release v0.9.0"));
        assert!(r.line.contains("newer build is out"));

        // Same / older: never claims a new build.
        let same = r#"{"tag_name":"v0.8.1","assets":[]}"#;
        let r = update_report("0.8.1", || Ok(same.to_string()), |_| unreachable!());
        assert_eq!(r.kind, UpdateKind::Same);
        assert!(r.line.contains("same as installed"));
        assert!(r.apk_url.is_none());
        let older = r#"{"tag_name":"v0.7.0","assets":[]}"#;
        let r = update_report("0.8.1", || Ok(older.to_string()), |_| unreachable!());
        assert_eq!(r.kind, UpdateKind::Older);
        assert!(r.line.contains("older than installed"));

        // No release published yet (GitHub 404).
        let r = update_report(
            "0.8.1",
            || Err("GitHub says this repository has no published release yet (HTTP 404)".into()),
            |_| unreachable!(),
        );
        assert_eq!(r.kind, UpdateKind::NoRelease);
        assert!(r.line.contains("no published release yet"));
        assert!(!r.line.contains("newer"));

        // GitHub says no (other HTTP error).
        let r = update_report("0.8.1", || Err("GitHub says no (HTTP 403)".into()), |_| {
            unreachable!()
        });
        assert_eq!(r.kind, UpdateKind::GithubNo);
        assert!(r.line.contains("HTTP 403"));

        // No network.
        let r = update_report(
            "0.8.1",
            || Err("connect api.github.com: network unreachable".into()),
            |_| unreachable!(),
        );
        assert_eq!(r.kind, UpdateKind::NoNetwork);
        assert!(r.line.contains("no network"));
        assert!(r.line.contains("network unreachable"));

        // Newer release with no APK file.
        let no_apk = r#"{"tag_name":"v0.9.0","assets":[{"name":"notes.txt","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/notes.txt"}]}"#;
        let r = update_report("0.8.1", || Ok(no_apk.to_string()), |_| unreachable!());
        assert_eq!(r.kind, UpdateKind::NoApk);
        assert!(r.line.contains("has no APK file"));
        assert!(r.apk_url.is_none());

        // SHA256SUMS missing: plain note, download still possible.
        let no_sums = r#"{"tag_name":"v0.9.0","assets":[{"name":"qumi-debug.apk","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/qumi-debug.apk"}]}"#;
        let r = update_report("0.8.1", || Ok(no_sums.to_string()), |_| {
            unreachable!()
        });
        assert_eq!(r.kind, UpdateKind::Newer);
        assert!(r.sums_url.is_none());
        assert!(r.apk_sha256.is_none());
        assert!(r.checksum_note.contains("SHA256SUMS missing"));

        // SHA256SUMS has no line for the APK: plain note, no hash.
        let r = update_report("0.8.1", || Ok(RELEASE_JSON.to_string()), |_| {
            Ok("deadbeef  something-else.apk\n".to_string())
        });
        assert!(r.apk_sha256.is_none());
        assert!(r.checksum_note.contains("no entry for qumi-debug.apk"));
    }

    #[test]
    fn update_json_never_invents_a_release_and_escapes_text() {
        let json = update_json(
            "0.8.1",
            || Err("GitHub says this repository has no published release yet (HTTP 404)".into()),
            |_| unreachable!(),
        );
        assert!(json.contains("\"status\":\"no_release\""));
        assert!(json.contains("\"newest\":null"));
        assert!(json.contains("\"apk_url\":null"));
        assert!(json.contains("\"installed\":\"0.8.1\""));
        assert!(!json.contains("v0."));

        let json = update_json("0.8.1", || Ok(RELEASE_JSON.to_string()), |_| {
            Ok(format!("{}  qumi-debug.apk\n", APK_HASH))
        });
        assert!(json.contains("\"status\":\"newer\""));
        assert!(json.contains("\"newest\":\"v0.9.0\""));
        assert!(json.contains("qumi-debug.apk"));
        assert!(json.contains(APK_HASH));
        assert!(!json.contains('\n'));
    }

    #[test]
    fn models_report_has_one_honest_state_for_each_case() {
        let rel = r#"{"tag_name":"v0.9.0","assets":[{"name":"tiny-q4.gguf","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/tiny-q4.gguf","size":123456789},{"name":"small.gguf","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/small.gguf"},{"name":"SHA256SUMS","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/SHA256SUMS","size":80},{"name":"qumi-debug.apk","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/qumi-debug.apk"}]}"#;
        let r = models_report(|| Ok(rel.to_string()), |_| {
            Ok(format!("{}  tiny-q4.gguf\n", APK_HASH))
        });
        assert_eq!(r.kind, "ok");
        assert_eq!(r.release.as_deref(), Some("v0.9.0"));
        assert_eq!(r.models.len(), 2);
        assert_eq!(r.models[0].name, "tiny-q4.gguf");
        assert_eq!(r.models[0].size, Some(123456789));
        assert_eq!(r.models[0].sha256.as_deref(), Some(APK_HASH));
        // Missing size or checksum stays honestly unknown.
        assert_eq!(r.models[1].name, "small.gguf");
        assert_eq!(r.models[1].size, None);
        assert_eq!(r.models[1].sha256, None);
        // Release with no model asset.
        let no_models = r#"{"tag_name":"v0.9.0","assets":[{"name":"qumi-debug.apk","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/qumi-debug.apk"}]}"#;
        let r = models_report(|| Ok(no_models.to_string()), |_| unreachable!());
        assert_eq!(r.kind, "no_models");
        assert!(r.line.contains("no model is published yet"));
        // No release published yet (GitHub 404).
        let r = models_report(
            || Err("GitHub says this repository has no published release yet (HTTP 404)".into()),
            |_| unreachable!(),
        );
        assert_eq!(r.kind, "no_release");
        assert!(r.line.contains("no model is published yet"));
        // GitHub says no.
        let r = models_report(|| Err("GitHub says no (HTTP 403)".into()), |_| unreachable!());
        assert_eq!(r.kind, "github_no");
        // No network.
        let r = models_report(
            || Err("connect api.github.com: network unreachable".into()),
            |_| unreachable!(),
        );
        assert_eq!(r.kind, "no_network");
        assert!(r.line.contains("no network"));
        // An asset link outside this repo is refused.
        let evil = r#"{"tag_name":"v0.9.0","assets":[{"name":"tiny.gguf","browser_download_url":"https://evil.example/tiny.gguf","size":10}]}"#;
        let r = models_report(|| Ok(evil.to_string()), |_| unreachable!());
        assert_eq!(r.kind, "no_models");
        assert!(r.models.is_empty());
    }

    #[test]
    fn models_json_is_plain_and_keeps_unknowns_null() {
        let rel = r#"{"tag_name":"v0.9.0","assets":[{"name":"tiny.gguf","browser_download_url":"https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/tiny.gguf"}]}"#;
        let json = models_json(|| Ok(rel.to_string()), |_| unreachable!());
        assert!(json.contains("\"status\":\"ok\""));
        assert!(json.contains("\"release\":\"v0.9.0\""));
        assert!(json.contains("\"size\":null"));
        assert!(json.contains("\"sha256\":null"));
        assert!(!json.contains('\n'));
        let json = models_json(
            || Err("GitHub says this repository has no published release yet (HTTP 404)".into()),
            |_| unreachable!(),
        );
        assert!(json.contains("\"status\":\"no_release\""));
        assert!(json.contains("\"models\":[]"));
        assert!(json.contains("no model is published yet"));
    }

    #[test]
    fn release_asset_urls_are_limited_to_this_repo() {
        assert!(is_release_asset_url(
            "https://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/SHA256SUMS"
        ));
        assert!(!is_release_asset_url(
            "https://evil.example/OpenFiddles/Qumi/releases/download/v0.9.0/SHA256SUMS"
        ));
        assert!(!is_release_asset_url(
            "http://github.com/OpenFiddles/Qumi/releases/download/v0.9.0/SHA256SUMS"
        ));
    }
}

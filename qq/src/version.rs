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
        return Err(format!("GitHub replied HTTP {status}"));
    }
    Ok(body)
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
}

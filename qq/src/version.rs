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
}

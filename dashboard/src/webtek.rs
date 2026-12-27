//! WebTek (OpenFiddles account) API client — real client code against a
//! documented contract, with an offline mock transport for tests.
//!
//! Honesty: no WebTek server exists yet (docs/WEBTEK.md: deliberately
//! last). This is the client half, built so the day a server exists the
//! dashboard/desktop/iOS talk the same protocol. Contract assumed here
//! (change in one place when the server lands):
//!   GET  /api/me                 -> {"id":..,"name":..}
//!   GET  /api/devices            -> {"devices":[{name,kind,last_seen_unix}]}
//!   POST /api/devices/register   {"name":..,"kind":..}
//!   GET  /api/sync/manifest      -> {"files":[{"path":..,"sha256":..,"bytes":N}]}
//!   POST /api/sync/plan          {"files":[...]} -> plan (see diff_manifests)
//!   POST /api/sync/merge         {"confirm":true,"files":[...]} (asked-first)
//! Auth: `Authorization: Bearer <token>`, token from env only
//! (QUMI_WEBTEK_TOKEN), never logged, never in a URL, never persisted by
//! this code. Base URL must be https, except http on localhost for dev.
//! https transport = curl subprocess (std has no TLS); http = TcpStream.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::env_install::download_https;
use crate::qq_proxy::{parse_http_endpoint, request as http_request};
use crate::{json_escape, sha256_hex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestEntry {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}

/// Hash the syncable files under a data dir (her files, not caches):
/// top-level files plus qq.agent/**, skipping tmp/ and env/.
pub fn local_manifest(data_dir: &Path) -> Vec<ManifestEntry> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<ManifestEntry>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if name == "tmp" || name == "env" || name == "cache" {
                    continue;
                }
                walk(root, &p, out);
            } else if let Ok(bytes) = fs::read(&p) {
                if let Ok(rel) = p.strip_prefix(root) {
                    out.push(ManifestEntry {
                        path: rel.to_string_lossy().replace('\\', "/"),
                        sha256: sha256_hex(&bytes),
                        bytes: bytes.len() as u64,
                    });
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(data_dir, data_dir, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergePlan {
    pub only_local: Vec<String>,
    pub only_remote: Vec<String>,
    pub identical: Vec<String>,
    /// Same path, different hash: keep BOTH versions, user/Qumi decides.
    /// Never last-writer-wins by stealth (WEBTEK.md rule).
    pub conflicts: Vec<String>,
}

pub fn diff_manifests(local: &[ManifestEntry], remote: &[ManifestEntry]) -> MergePlan {
    let l: BTreeMap<&str, &str> = local.iter().map(|e| (e.path.as_str(), e.sha256.as_str())).collect();
    let r: BTreeMap<&str, &str> = remote.iter().map(|e| (e.path.as_str(), e.sha256.as_str())).collect();
    let mut plan = MergePlan::default();
    for (path, hash) in &l {
        match r.get(path) {
            None => plan.only_local.push(path.to_string()),
            Some(rh) if rh == hash => plan.identical.push(path.to_string()),
            Some(_) => plan.conflicts.push(path.to_string()),
        }
    }
    for path in r.keys() {
        if !l.contains_key(path) {
            plan.only_remote.push(path.to_string());
        }
    }
    plan
}

pub fn manifest_json(entries: &[ManifestEntry]) -> String {
    let items: Vec<String> = entries
        .iter()
        .map(|e| {
            format!(
                "{{\"path\":\"{}\",\"sha256\":\"{}\",\"bytes\":{}}}",
                json_escape(&e.path), e.sha256, e.bytes
            )
        })
        .collect();
    format!("{{\"files\":[{}]}}", items.join(","))
}

pub fn plan_json(plan: &MergePlan) -> String {
    let arr = |v: &[String]| {
        v.iter().map(|s| format!("\"{}\"", json_escape(s))).collect::<Vec<_>>().join(",")
    };
    format!(
        "{{\"only_local\":[{}],\"only_remote\":[{}],\"identical\":[{}],\"conflicts\":[{}],\
         \"rule\":\"conflicts keep both versions; merge asks first, never silent overwrite\"}}",
        arr(&plan.only_local), arr(&plan.only_remote), arr(&plan.identical), arr(&plan.conflicts)
    )
}

/// Transport seam so tests run fully offline against a mock.
pub trait Transport {
    fn call(&self, method: &str, path: &str, body: Option<&str>) -> Result<(u16, String), String>;
}

pub struct WebTekClient<T: Transport> {
    pub transport: T,
}

impl<T: Transport> WebTekClient<T> {
    pub fn me(&self) -> Result<String, String> {
        let (status, body) = self.transport.call("GET", "/api/me", None)?;
        ok_body(status, body)
    }
    pub fn devices(&self) -> Result<String, String> {
        let (status, body) = self.transport.call("GET", "/api/devices", None)?;
        ok_body(status, body)
    }
    pub fn register_device(&self, name: &str, kind: &str) -> Result<String, String> {
        let body = format!(
            "{{\"name\":\"{}\",\"kind\":\"{}\"}}",
            json_escape(name), json_escape(kind)
        );
        let (status, resp) = self.transport.call("POST", "/api/devices/register", Some(&body))?;
        ok_body(status, resp)
    }
    pub fn remote_manifest(&self) -> Result<String, String> {
        let (status, body) = self.transport.call("GET", "/api/sync/manifest", None)?;
        ok_body(status, body)
    }
    pub fn sync_plan(&self, local: &[ManifestEntry]) -> Result<String, String> {
        let (status, body) =
            self.transport.call("POST", "/api/sync/plan", Some(&manifest_json(local)))?;
        ok_body(status, body)
    }
    /// Merge is asked-first: refuses locally unless `user_confirmed`.
    pub fn sync_merge(&self, local: &[ManifestEntry], user_confirmed: bool) -> Result<String, String> {
        if !user_confirmed {
            return Err("merge asks first: confirm after seeing the diff/plan".into());
        }
        let body = format!(
            "{{\"confirm\":true,\"files\":{}}}",
            &manifest_json(local)["{\"files\":".len()..manifest_json(local).len() - 1]
        );
        let (status, resp) = self.transport.call("POST", "/api/sync/merge", Some(&body))?;
        ok_body(status, resp)
    }
}

fn ok_body(status: u16, body: String) -> Result<String, String> {
    if (200..300).contains(&status) {
        Ok(body)
    } else {
        Err(format!("WebTek answered {status}: {}", body.chars().take(200).collect::<String>()))
    }
}

/// Real transport. https via curl (token passed via a curl config on
/// stdin, not argv, so it does not show in `ps`); http only for
/// localhost dev servers.
pub struct HttpTransport {
    pub base_url: String,
    pub token: String,
}

impl HttpTransport {
    pub fn new(base_url: &str, token: &str) -> Result<Self, String> {
        let base = base_url.trim().trim_end_matches('/').to_string();
        let localhost_http = base.starts_with("http://127.0.0.1")
            || base.starts_with("http://localhost")
            || base.starts_with("http://[::1]");
        if !base.starts_with("https://") && !localhost_http {
            return Err(
                "WebTek base URL must be https:// (http only for localhost dev)".into(),
            );
        }
        if token.trim().is_empty() {
            return Err("no WebTek token (set QUMI_WEBTEK_TOKEN; never hard-code one)".into());
        }
        Ok(Self { base_url: base, token: token.to_string() })
    }
}

impl Transport for HttpTransport {
    fn call(&self, method: &str, path: &str, body: Option<&str>) -> Result<(u16, String), String> {
        if let Some(rest) = self.base_url.strip_prefix("http://") {
            let ep = parse_http_endpoint(&format!("http://{rest}"))?;
            let headers = vec![
                ("Authorization".to_string(), format!("Bearer {}", self.token)),
                ("Content-Type".to_string(), "application/json".to_string()),
            ];
            let resp = http_request(&ep, method, path, &headers, body.unwrap_or("").as_bytes())?;
            return Ok((resp.status, String::from_utf8_lossy(&resp.body).into_owned()));
        }
        // https: curl with config on stdin (token not in argv/ps).
        // download_https is GET-only, so POSTs need their own curl call.
        if method == "GET" && body.is_none() {
            // Still needs the auth header; use the config-stdin path below.
        }
        let _ = download_https; // (kept: env downloads share the https rule)
        use std::io::Write;
        let url = format!("{}{path}", self.base_url);
        let mut config = format!(
            "url = \"{url}\"\nrequest = \"{method}\"\nheader = \"Authorization: Bearer {}\"\nheader = \"Content-Type: application/json\"\nsilent\nshow-error\nproto = \"=https\"\nmax-time = 60\nwrite-out = \"\\n%{{http_code}}\"\n",
            self.token.replace('"', "")
        );
        if let Some(b) = body {
            // Body via stdin would clash with config stdin; use a temp
            // file with owner-only intent and delete it right after.
            let tmp = std::env::temp_dir()
                .join(format!("qq-webtek-body-{}", std::process::id()));
            fs::write(&tmp, b).map_err(|e| e.to_string())?;
            config.push_str(&format!("data-binary = \"@{}\"\n", tmp.display()));
            let result = run_curl_config(&config);
            let _ = fs::remove_file(&tmp);
            return result;
        }
        let _ = Write::write_all(&mut std::io::sink(), b"");
        run_curl_config(&config)
    }
}

fn run_curl_config(config: &str) -> Result<(u16, String), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("curl")
        .args(["-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl unavailable for https WebTek transport: {e}"))?;
    child
        .stdin
        .as_mut()
        .ok_or("curl stdin")?
        .write_all(config.as_bytes())
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "WebTek request failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = text.rsplit_once('\n').unwrap_or((&text, "0"));
    Ok((code.trim().parse().unwrap_or(0), body.to_string()))
}

/// Offline mock for tests: records calls, replies from a route table.
pub struct MockTransport {
    pub routes: BTreeMap<String, (u16, String)>,
    pub calls: std::sync::Mutex<Vec<String>>,
}

impl Transport for MockTransport {
    fn call(&self, method: &str, path: &str, body: Option<&str>) -> Result<(u16, String), String> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{method} {path} {}", body.unwrap_or("")));
        self.routes
            .get(&format!("{method} {path}"))
            .cloned()
            .ok_or_else(|| format!("mock has no route {method} {path}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, hash: &str) -> ManifestEntry {
        ManifestEntry { path: path.into(), sha256: hash.into(), bytes: 1 }
    }

    #[test]
    fn diff_keeps_conflicts_both_ways() {
        let local = vec![entry("a", "1"), entry("b", "2"), entry("c", "3")];
        let remote = vec![entry("a", "1"), entry("b", "9"), entry("d", "4")];
        let plan = diff_manifests(&local, &remote);
        assert_eq!(plan.identical, ["a"]);
        assert_eq!(plan.conflicts, ["b"]);
        assert_eq!(plan.only_local, ["c"]);
        assert_eq!(plan.only_remote, ["d"]);
    }

    #[test]
    fn client_against_offline_mock() {
        let mut routes = BTreeMap::new();
        routes.insert("GET /api/me".to_string(), (200, "{\"name\":\"Alyshia\"}".to_string()));
        routes.insert(
            "POST /api/devices/register".to_string(),
            (200, "{\"registered\":\"phone\"}".to_string()),
        );
        let client = WebTekClient {
            transport: MockTransport { routes, calls: std::sync::Mutex::new(Vec::new()) },
        };
        assert!(client.me().unwrap().contains("Alyshia"));
        assert!(client.register_device("phone", "android").is_ok());
        // Merge refuses without explicit confirmation, before any call.
        assert!(client.sync_merge(&[], false).is_err());
        let calls = client.transport.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls[1].contains("\"name\":\"phone\""));
    }

    #[test]
    fn transport_requires_https_and_token() {
        assert!(HttpTransport::new("http://webtek.example.com", "t").is_err());
        assert!(HttpTransport::new("https://webtek.example.com", "").is_err());
        assert!(HttpTransport::new("https://webtek.example.com", "t").is_ok());
        assert!(HttpTransport::new("http://127.0.0.1:9000", "t").is_ok());
    }

    #[test]
    fn local_manifest_hashes_and_skips_tmp() {
        let dir = crate::tests::test_tmp_root().join(format!("qq-webtek-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("tmp")).unwrap();
        fs::write(dir.join("diary.txt"), "dear diary").unwrap();
        fs::write(dir.join("tmp/junk"), "x").unwrap();
        let m = local_manifest(&dir);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].path, "diary.txt");
        assert_eq!(m[0].sha256, sha256_hex(b"dear diary"));
        let _ = fs::remove_dir_all(&dir);
    }
}

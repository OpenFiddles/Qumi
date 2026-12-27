//! libqq-dashboard — Qumi's dashboard as a *separate* service.
//!
//! Std-only Rust. Serves the dashboard page (HTML/JS/CSS are allowed here,
//! in the dashboard service — this is not the phone app's WebView UI) plus a
//! small token-authenticated JSON/file API:
//!
//!   GET  /                              dashboard page (static shell, no data)
//!   GET  /app.js  /styles.css           static assets
//!   GET  /api/health                    liveness (no auth, no data)
//!   GET  /api/sections                  the nine dashboard sections
//!   GET  /api/devices                   registered devices        [auth]
//!   POST /api/devices/register          {"name":"..","kind":".."} [auth]
//!   GET  /api/stats                     file/train counts         [auth]
//!   GET  /api/files                     list shared files         [auth]
//!   GET  /api/files/download?path=rel   download one file         [auth]
//!   POST /api/files/upload?path=rel     upload raw body           [auth]
//!   POST /api/train                     append training text      [auth]
//!   GET  /api/dreams  /api/diary        read data-dir files       [auth]
//!   GET  /api/host                      host info                 [auth]
//!   GET  /api/settings                  tools/env settings        [auth]
//!   POST /api/settings/tools            {"tools":"bundled|termux|system"}
//!   GET  /api/env/plan?distro=alpine&arch=aarch64&version=3.22.2  [auth]
//!   POST /api/chat  /api/chat/stream    proxy to qq /api/say(/stream)
//!   GET  /api/qq/stats /api/qq/health   qq host proxy/health
//!   GET/POST /api/commands[/claim|/ack] device command queue
//!   GET/POST /api/jobs[/claim|/ack]     workload-sharing job queue
//!   GET  /api/train/inbox|status  POST /api/train/forward|cancel
//!   GET  /api/stats.svg /api/stats/history  real-data graphs
//!   GET  /api/tools                     ffmpeg/node/browser detection
//!   GET  /api/env/status  POST /api/env/install  libqq-env real install
//!   GET  /api/webtek/status|me|devices  POST register; GET /api/sync/plan
//!   GET  /api/models[?ram_bytes=N]      sideloaded models + fit    [auth]
//!   POST /api/models/check              {"path":"x.gguf"} header+fit [auth]
//!   GET  /api/stream/ffmpeg-command?platform=linux-x11             [auth]
//!   POST /api/stream/start|stop  GET /api/stream/screen (MJPEG relay)
//!        screen capture only behind consent flag + explicit consent
//!
//! Honesty labels: device *control* (screen stream, remote input) is a
//! scaffold — this service builds the exact ffmpeg command and documents
//! Termux hosting, but does not itself capture a screen. The tiny-Linux-env
//! installer (`libqq-env.so` plan) is NOT bundled and NOT on by default; it
//! only produces a download plan from official mirrors with checksum
//! verification. Nothing here bypasses any OS permission: every capability
//! still needs the host OS / user to grant it.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub mod env_install;
pub mod jobs;
pub mod models;
pub mod qq_proxy;
pub mod webtek;

pub const SECTIONS: [&str; 10] = [
    "Connected Devices",
    "Statistics",
    "Web Page",
    "Settings",
    "Train",
    "Live",
    "Dreams",
    "Diary",
    // Models added for V1 (sideloaded open-weight models + fit check),
    // after Alyshia's original nine, before My Host.
    "Models",
    "My Host",
];

pub const MAX_UPLOAD_BYTES: usize = 64 * 1024 * 1024;
pub const DEFAULT_PORT: u16 = 7878;

// ---------------------------------------------------------------- config

/// Where ffmpeg / browser / node come from. User's choice, never silent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolsChoice {
    /// Tools bundled with the Qumi install (bigger install, works offline).
    Bundled,
    /// Tools from Termux on Android (`pkg install ffmpeg nodejs`).
    Termux,
    /// Tools already on the host PATH (desktop Linux/macOS/Windows).
    System,
}

impl ToolsChoice {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bundled" => Some(Self::Bundled),
            "termux" => Some(Self::Termux),
            "system" => Some(Self::System),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::Termux => "termux",
            Self::System => "system",
        }
    }
    /// How a tool is invoked under this choice. Returns argv[0] candidates.
    pub fn tool_path(&self, tool: &str) -> String {
        match self {
            Self::Bundled => format!("qq.tools/{tool}"),
            Self::Termux => format!("/data/data/com.termux/files/usr/bin/{tool}"),
            Self::System => tool.to_string(),
        }
    }
    pub fn install_hint(&self) -> &'static str {
        match self {
            Self::Bundled => "bundled with Qumi; nothing to install (larger download)",
            Self::Termux => "in Termux: pkg install ffmpeg nodejs (browser = your Android browser)",
            Self::System => "install ffmpeg/node with your OS package manager",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: String,
    pub port: u16,
    /// Bearer token. Empty token = refuse to serve the API (fail closed).
    pub token: String,
    /// Qumi data dir (dreams/diary/train inbox live here).
    pub data_dir: PathBuf,
    /// Only files under here can be listed/downloaded/uploaded.
    pub share_dir: PathBuf,
    pub tools: ToolsChoice,
    /// libqq-env tiny-Linux env: NOT bundled, NOT default. Explicit opt-in.
    pub env_installer_enabled: bool,
    /// qq host this dashboard talks to (`qq serve`, default port 7777).
    /// Chat/stats/train proxy here; dashboard never fakes her replies.
    pub qq_endpoint: String,
    /// Token for the qq host (X-Qq-Token). Never written back/logged.
    pub qq_token: String,
    /// Screen-stream consent: off by default, explicit opt-in. Even then
    /// the OS capture permission is the host user's to grant.
    pub stream_consent_enabled: bool,
    /// WebTek base URL ("" = unconfigured; local-first works without).
    pub webtek_url: String,
    /// WebTek token, env only (QUMI_WEBTEK_TOKEN). Never persisted.
    pub webtek_token: String,
    /// Sideloaded-models dir. None = derive from data_dir
    /// (`<data_dir>/qq.agent/models`, qq's registry layout, else
    /// `<data_dir>/models`) — see models::resolve_models_dir.
    pub models_dir: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1".into(),
            port: DEFAULT_PORT,
            token: String::new(),
            data_dir: PathBuf::from("qq.data"),
            share_dir: PathBuf::from("qq.data/share"),
            tools: ToolsChoice::System,
            env_installer_enabled: false,
            qq_endpoint: "http://127.0.0.1:7777".into(),
            qq_token: String::new(),
            stream_consent_enabled: false,
            webtek_url: String::new(),
            webtek_token: String::new(),
            models_dir: None,
        }
    }
}

impl Config {
    /// Parse `key=value` lines (settings file). Unknown keys are ignored,
    /// bad values keep the default — a typo must not open the service up.
    pub fn from_kv(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let (k, v) = (k.trim(), v.trim());
                match k {
                    "bind" => c.bind = v.into(),
                    "port" => {
                        if let Ok(p) = v.parse() {
                            c.port = p;
                        }
                    }
                    "token" => c.token = v.into(),
                    "data_dir" => c.data_dir = PathBuf::from(v),
                    "share_dir" => c.share_dir = PathBuf::from(v),
                    "tools" => {
                        if let Some(t) = ToolsChoice::parse(v) {
                            c.tools = t;
                        }
                    }
                    "env_installer_enabled" => {
                        c.env_installer_enabled = matches!(v, "true" | "yes" | "1")
                    }
                    "qq_endpoint" => c.qq_endpoint = v.into(),
                    "qq_token" => c.qq_token = v.into(),
                    "stream_consent_enabled" => {
                        c.stream_consent_enabled = matches!(v, "true" | "yes" | "1")
                    }
                    "webtek_url" => c.webtek_url = v.into(),
                    "models_dir" => {
                        if !v.is_empty() {
                            c.models_dir = Some(PathBuf::from(v));
                        }
                    }
                    _ => {}
                }
            }
        }
        c
    }

    pub fn to_kv(&self) -> String {
        let models_dir = self
            .models_dir
            .as_ref()
            .map(|d| format!("models_dir={}\n", d.display()))
            .unwrap_or_default();
        format!(
            "bind={}\nport={}\ndata_dir={}\nshare_dir={}\ntools={}\nenv_installer_enabled={}\nqq_endpoint={}\nstream_consent_enabled={}\nwebtek_url={}\n{models_dir}",
            self.bind,
            self.port,
            self.data_dir.display(),
            self.share_dir.display(),
            self.tools.as_str(),
            self.env_installer_enabled,
            self.qq_endpoint,
            self.stream_consent_enabled,
            self.webtek_url
        )
        // tokens deliberately NOT written back out here.
    }
}

// ---------------------------------------------------------------- auth

/// Constant-time comparison so token checks don't leak via timing.
pub fn token_matches(expected: &str, given: &str) -> bool {
    if expected.is_empty() {
        return false; // fail closed: no token configured = no API access
    }
    let (a, b) = (expected.as_bytes(), given.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

fn request_token(headers: &BTreeMap<String, String>) -> &str {
    if let Some(v) = headers.get("x-qumi-token") {
        return v.trim();
    }
    if let Some(v) = headers.get("authorization") {
        if let Some(t) = v.strip_prefix("Bearer ") {
            return t.trim();
        }
    }
    ""
}

// ---------------------------------------------------------------- paths

/// Resolve `rel` inside `root`, rejecting absolute paths, `..`, NUL and
/// anything that canonicalizes outside the root (symlink escape included
/// when the target exists). This is the file-transfer safety core.
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.contains('\0') {
        return Err("empty or invalid path".into());
    }
    let rel_path = Path::new(rel);
    let mut out = root.to_path_buf();
    for comp in rel_path.components() {
        match comp {
            Component::Normal(c) => out.push(c),
            Component::CurDir => {}
            _ => return Err("path traversal rejected".into()),
        }
    }
    if out == root {
        return Err("path must name a file".into());
    }
    // If the target (or its parent) exists, canonical form must stay inside.
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let probe = if out.exists() {
        out.clone()
    } else {
        out.parent().map(|p| p.to_path_buf()).unwrap_or(out.clone())
    };
    if let Ok(canon) = probe.canonicalize() {
        if !canon.starts_with(&root_canon) {
            return Err("path escapes share directory".into());
        }
    }
    Ok(out)
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn query_params(query: &str) -> BTreeMap<String, String> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (url_decode(k), url_decode(v)))
        .collect()
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Tiny field extractor for flat JSON objects we accept ({"k":"v"}).
/// Not a general JSON parser — inputs are our own dashboard's.
pub fn json_field(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let start = body.find(&needle)? + needle.len();
    let rest = body[start..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Numeric twin of `json_field` for flat objects ({"ram_bytes":123}).
/// Also accepts a quoted number ({"ram_bytes":"123"}).
pub fn json_u64_field(body: &str, key: &str) -> Option<u64> {
    if let Some(s) = json_field(body, key) {
        return s.trim().parse().ok();
    }
    let needle = format!("\"{key}\"");
    let start = body.find(&needle)? + needle.len();
    let rest = body[start..].trim_start().strip_prefix(':')?.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

// ---------------------------------------------------------------- sha256
// Small self-contained SHA-256 (std has none) for env-download checksums.

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

/// Verify downloaded bytes against an expected hex SHA-256 (from the
/// mirror's published .sha256 file). Mismatch = refuse, always.
pub fn verify_sha256(data: &[u8], expected_hex: &str) -> bool {
    let expected = expected_hex.trim().to_ascii_lowercase();
    expected.len() == 64 && token_matches(&sha256_hex(data), &expected)
}

// ------------------------------------------------- libqq-env.so installer
// Tiny Linux environment for the dashboard host. Design rules (Alyshia's
// plan): NOT bundled by default, NOT downloaded silently, ONLY from the
// distro's official mirrors, checksum-verified before anything is unpacked,
// and it grants no permissions by itself — display access still goes
// through the host OS (see README "display access").

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvDistro {
    Alpine,
    TinyCore,
}

impl EnvDistro {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "alpine" => Some(Self::Alpine),
            "tinycore" | "tiny-core" | "tcl" => Some(Self::TinyCore),
            _ => None,
        }
    }
    /// The only hosts downloads may come from. Anything else is refused,
    /// even if a config file or a redirect asks for it.
    pub fn official_hosts(&self) -> &'static [&'static str] {
        match self {
            Self::Alpine => &["dl-cdn.alpinelinux.org"],
            Self::TinyCore => &["tinycorelinux.net", "www.tinycorelinux.net"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvPlan {
    pub distro: EnvDistro,
    pub arch: String,
    pub version: String,
    pub url: String,
    pub checksum_url: String,
    pub checksum_kind: &'static str, // "sha256" | "md5 (upstream only; weaker)"
    pub bundled_by_default: bool,    // always false — documented in plan
}

fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 16
        && v.chars().all(|c| c.is_ascii_digit() || c == '.')
        && !v.starts_with('.')
        && !v.ends_with('.')
}

fn valid_arch(a: &str) -> bool {
    matches!(a, "x86_64" | "aarch64" | "armv7" | "armhf" | "x86" | "riscv64")
}

/// Build a download plan. Pure: no network, no writes. The caller must
/// still (1) have `env_installer_enabled`, (2) show the user the URL,
/// (3) download, (4) `verify_sha256` against the checksum file, and only
/// then (5) unpack into the env dir. Skipping verification is not an option
/// this API offers.
pub fn env_plan(distro: EnvDistro, arch: &str, version: &str) -> Result<EnvPlan, String> {
    if !valid_arch(arch) {
        return Err(format!("unsupported arch: {arch}"));
    }
    if !valid_version(version) {
        return Err(format!("bad version: {version}"));
    }
    let plan = match distro {
        EnvDistro::Alpine => {
            // e.g. version 3.22.2 -> branch v3.22
            let branch: Vec<&str> = version.split('.').take(2).collect();
            if branch.len() < 2 {
                return Err("alpine version needs major.minor.patch".into());
            }
            let file = format!("alpine-minirootfs-{version}-{arch}.tar.gz");
            let base = format!(
                "https://dl-cdn.alpinelinux.org/alpine/v{}.{}/releases/{arch}",
                branch[0], branch[1]
            );
            EnvPlan {
                distro,
                arch: arch.into(),
                version: version.into(),
                url: format!("{base}/{file}"),
                checksum_url: format!("{base}/{file}.sha256"),
                checksum_kind: "sha256",
                bundled_by_default: false,
            }
        }
        EnvDistro::TinyCore => {
            // TinyCore publishes per-major dirs, e.g. 16.x/aarch64/release/
            let major = version.split('.').next().unwrap_or("");
            let tc_arch = match arch {
                "x86_64" => "x86_64",
                "aarch64" | "armv7" | "armhf" => "armv7", // piCore line
                "x86" => "x86",
                _ => return Err(format!("tinycore has no {arch} build")),
            };
            let base = format!("https://tinycorelinux.net/{major}.x/{tc_arch}/release");
            EnvPlan {
                distro,
                arch: arch.into(),
                version: version.into(),
                url: format!("{base}/distribution_files/rootfs.gz"),
                checksum_url: format!("{base}/distribution_files/md5.txt"),
                checksum_kind: "md5 (upstream only; weaker — prefer Alpine)",
                bundled_by_default: false,
            }
        }
    };
    if !url_host_allowed(&plan.url, distro.official_hosts()) {
        return Err("plan URL host is not an official mirror".into());
    }
    Ok(plan)
}

pub fn url_host_allowed(url: &str, hosts: &[&str]) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false; // https only, no exceptions
    };
    let host = rest.split('/').next().unwrap_or("");
    let host = host.split('@').last().unwrap_or(""); // no userinfo tricks
    let host = host.split(':').next().unwrap_or("");
    hosts.contains(&host)
}

/// Gate before any download happens.
pub fn env_install_gate(config: &Config, user_confirmed: bool) -> Result<(), String> {
    if !config.env_installer_enabled {
        return Err(
            "libqq-env installer is off (not bundled, not default). \
             Enable it in Settings first."
                .into(),
        );
    }
    if !user_confirmed {
        return Err("user must confirm the exact download URL first".into());
    }
    Ok(())
}

// ------------------------------------------------------- device control

/// Build an ffmpeg screen-stream command as argv (never a shell string, so
/// nothing in it can be shell-injected). SCAFFOLD: the dashboard shows this
/// command and the host runs it only with the user's OS-level screen-capture
/// permission. Android has no ffmpeg screen grab without MediaProjection /
/// root — the honest Android route is scrcpy or Termux + a capture app the
/// user starts; we say so instead of pretending.
pub fn ffmpeg_stream_command(tools: ToolsChoice, platform: &str, target: &str) -> Result<Vec<String>, String> {
    if target.contains(|c: char| c.is_whitespace() || matches!(c, ';' | '|' | '&' | '$' | '`' | '"' | '\'')) {
        return Err("bad stream target".into());
    }
    let ff = tools.tool_path("ffmpeg");
    let mut args: Vec<String> = vec![ff, "-y".into()];
    let input: &[&str] = match platform {
        "linux-x11" => &["-f", "x11grab", "-framerate", "15", "-i", ":0.0"],
        "linux-wayland" => {
            return Err(
                "Wayland capture needs the compositor's portal (PipeWire) — \
                 ffmpeg alone cannot grab it; use the OS share dialog"
                    .into(),
            )
        }
        "windows" => &["-f", "gdigrab", "-framerate", "15", "-i", "desktop"],
        "macos" => &["-f", "avfoundation", "-framerate", "15", "-i", "1:none"],
        "android-termux" => {
            return Err(
                "Android screen capture needs MediaProjection consent in an app \
                 (or scrcpy from a computer); Termux ffmpeg cannot grab the \
                 screen by itself — no permission bypass exists here"
                    .into(),
            )
        }
        other => return Err(format!("unknown platform: {other}")),
    };
    args.extend(input.iter().map(|s| s.to_string()));
    args.extend(
        ["-vf", "scale=1280:-2", "-c:v", "libx264", "-preset", "veryfast",
         "-tune", "zerolatency", "-f", "mpegts"]
            .iter()
            .map(|s| s.to_string()),
    );
    args.push(target.to_string());
    Ok(args)
}

/// MJPEG variant the dashboard relays to the Live viewer: ffmpeg writes
/// multipart JPEG to stdout, dashboard pipes it to the browser. Same
/// consent rules — spawned only after consent gate + explicit start.
pub fn ffmpeg_mjpeg_command(tools: ToolsChoice, platform: &str) -> Result<Vec<String>, String> {
    let base = ffmpeg_stream_command(tools, platform, "udp://127.0.0.1:8899")?;
    let cut = base.iter().position(|a| a == "-vf").unwrap_or(base.len());
    let mut args: Vec<String> = base[..cut].to_vec();
    args.extend(
        ["-vf", "scale=1280:-2", "-q:v", "7", "-f", "mpjpeg", "pipe:1"]
            .iter()
            .map(|s| s.to_string()),
    );
    Ok(args)
}

pub const TERMUX_HOSTING: &str = "\
Host the dashboard from Termux (Android):\n\
1. Install Termux from F-Droid (the Play Store build is outdated).\n\
2. pkg update && pkg install rust ffmpeg nodejs\n\
3. Copy the Qumi repo to ~/Qumi in Termux, then:\n\
     cd ~/Qumi/dashboard && cargo build --release\n\
4. Set a token and run it (LAN-visible only if you choose 0.0.0.0):\n\
     QUMI_DASH_TOKEN='pick-a-long-token' ./target/release/libqq-dashboard --bind 0.0.0.0\n\
5. Open http://<phone-ip>:7878/ on your other device and enter the token.\n\
Notes: Android may kill Termux in the background — use termux-wake-lock and\n\
exclude Termux from battery optimisation. Termux cannot grant screen,\n\
SMS, or other app permissions; those stay with the Android app + your\n\
explicit Android permission choices.";

// ---------------------------------------------------------------- state

#[derive(Clone, Debug)]
pub struct Device {
    pub name: String,
    pub kind: String,
    pub last_seen_unix: u64,
}

pub struct State {
    pub config: Mutex<Config>,
    pub devices: Mutex<Vec<Device>>,
    pub started_unix: u64,
    pub queues: jobs::Queues,
    pub chat_count: Mutex<u64>,
    /// (unix, devices, shared_bytes, train_bytes, jobs_done) samples
    /// recorded on each /api/stats call, for the Statistics graph.
    pub stats_samples: Mutex<Vec<(u64, u64, u64, u64, u64)>>,
    /// Running ffmpeg screen-stream child (stdout = MJPEG), if any.
    pub stream_child: Mutex<Option<std::process::Child>>,
}

impl State {
    pub fn new(config: Config) -> Self {
        let queues = jobs::Queues::load(&config.data_dir);
        Self {
            config: Mutex::new(config),
            devices: Mutex::new(Vec::new()),
            started_unix: now_unix(),
            queues,
            chat_count: Mutex::new(0),
            stats_samples: Mutex::new(Vec::new()),
            stream_child: Mutex::new(None),
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------- http

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub download_name: Option<String>,
}

impl Response {
    fn json(status: u16, body: String) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: body.into_bytes(),
            download_name: None,
        }
    }
    fn err(status: u16, msg: &str) -> Self {
        Self::json(status, format!("{{\"error\":\"{}\"}}", json_escape(msg)))
    }
}

const INDEX_HTML: &str = include_str!("../static/index.html");
const APP_JS: &str = include_str!("../static/app.js");
const STYLES_CSS: &str = include_str!("../static/styles.css");

fn list_files(root: &Path) -> Vec<(String, u64)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, u64)>) {
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(root, &p, out);
                } else if let Ok(meta) = e.metadata() {
                    if let Ok(rel) = p.strip_prefix(root) {
                        out.push((rel.to_string_lossy().replace('\\', "/"), meta.len()));
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn read_data_file(data_dir: &Path, name: &str) -> String {
    // Fixed names only — never user-supplied, so no traversal surface.
    fs::read_to_string(data_dir.join(name)).unwrap_or_default()
}

/// Pure-ish request handler: testable without sockets.
pub fn handle(state: &State, req: &Request) -> Response {
    let config = state.config.lock().unwrap().clone();
    let authed = token_matches(&config.token, request_token(&req.headers));
    let params = query_params(&req.query);

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => Response {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: INDEX_HTML.into(),
            download_name: None,
        },
        ("GET", "/app.js") => Response {
            status: 200,
            content_type: "text/javascript; charset=utf-8",
            body: APP_JS.into(),
            download_name: None,
        },
        ("GET", "/styles.css") => Response {
            status: 200,
            content_type: "text/css; charset=utf-8",
            body: STYLES_CSS.into(),
            download_name: None,
        },
        ("GET", "/api/health") => Response::json(200, "{\"ok\":true,\"service\":\"libqq-dashboard\"}".into()),
        ("GET", "/api/sections") => {
            let items: Vec<String> = SECTIONS.iter().map(|s| format!("\"{}\"", json_escape(s))).collect();
            Response::json(200, format!("{{\"sections\":[{}]}}", items.join(",")))
        }
        _ if !authed => Response::err(401, "missing or wrong token (X-Qumi-Token header)"),
        ("GET", "/api/devices") => {
            let devices = state.devices.lock().unwrap();
            let items: Vec<String> = devices
                .iter()
                .map(|d| {
                    format!(
                        "{{\"name\":\"{}\",\"kind\":\"{}\",\"last_seen_unix\":{}}}",
                        json_escape(&d.name),
                        json_escape(&d.kind),
                        d.last_seen_unix
                    )
                })
                .collect();
            Response::json(200, format!("{{\"devices\":[{}]}}", items.join(",")))
        }
        ("POST", "/api/devices/register") => {
            let body = String::from_utf8_lossy(&req.body);
            let name = json_field(&body, "name").unwrap_or_default();
            let kind = json_field(&body, "kind").unwrap_or_else(|| "unknown".into());
            if name.trim().is_empty() || name.len() > 80 {
                return Response::err(400, "device name required (max 80 chars)");
            }
            let mut devices = state.devices.lock().unwrap();
            devices.retain(|d| d.name != name);
            devices.push(Device {
                name: name.clone(),
                kind,
                last_seen_unix: now_unix(),
            });
            Response::json(200, format!("{{\"registered\":\"{}\"}}", json_escape(&name)))
        }
        ("GET", "/api/stats") => {
            let files = list_files(&config.share_dir);
            let shared_bytes: u64 = files.iter().map(|f| f.1).sum();
            let train_bytes = fs::metadata(config.data_dir.join("train-inbox.txt"))
                .map(|m| m.len())
                .unwrap_or(0);
            let device_count = state.devices.lock().unwrap().len();
            let (cmd_open, cmd_done, job_open, job_done) = state.queues.counts();
            {
                let mut samples = state.stats_samples.lock().unwrap();
                samples.push((
                    now_unix(),
                    device_count as u64,
                    shared_bytes,
                    train_bytes,
                    job_done as u64,
                ));
                if samples.len() > 500 {
                    let excess = samples.len() - 500;
                    samples.drain(..excess);
                }
            }
            Response::json(
                200,
                format!(
                    "{{\"uptime_seconds\":{},\"devices\":{},\"shared_files\":{},\
                     \"shared_bytes\":{},\"train_inbox_bytes\":{},\"sections\":{},\
                     \"commands_open\":{},\"commands_done\":{},\"jobs_open\":{},\
                     \"jobs_done\":{},\"chats\":{}}}",
                    now_unix().saturating_sub(state.started_unix),
                    device_count,
                    files.len(),
                    shared_bytes,
                    train_bytes,
                    SECTIONS.len(),
                    cmd_open,
                    cmd_done,
                    job_open,
                    job_done,
                    *state.chat_count.lock().unwrap()
                ),
            )
        }
        ("GET", "/api/files") => {
            let items: Vec<String> = list_files(&config.share_dir)
                .iter()
                .map(|(name, size)| format!("{{\"path\":\"{}\",\"bytes\":{}}}", json_escape(name), size))
                .collect();
            Response::json(200, format!("{{\"files\":[{}]}}", items.join(",")))
        }
        ("GET", "/api/files/download") => {
            let Some(rel) = params.get("path") else {
                return Response::err(400, "path query parameter required");
            };
            match safe_join(&config.share_dir, rel) {
                Ok(path) => match fs::read(&path) {
                    Ok(bytes) => Response {
                        status: 200,
                        content_type: "application/octet-stream",
                        body: bytes,
                        download_name: path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned()),
                    },
                    Err(_) => Response::err(404, "file not found"),
                },
                Err(e) => Response::err(400, &e),
            }
        }
        ("POST", "/api/files/upload") => {
            if req.body.len() > MAX_UPLOAD_BYTES {
                return Response::err(413, "upload too large (64 MiB max)");
            }
            let Some(rel) = params.get("path") else {
                return Response::err(400, "path query parameter required");
            };
            match safe_join(&config.share_dir, rel) {
                Ok(path) => {
                    if let Some(parent) = path.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    match fs::write(&path, &req.body) {
                        Ok(()) => Response::json(
                            200,
                            format!(
                                "{{\"saved\":\"{}\",\"bytes\":{}}}",
                                json_escape(rel),
                                req.body.len()
                            ),
                        ),
                        Err(e) => Response::err(500, &format!("write failed: {e}")),
                    }
                }
                Err(e) => Response::err(400, &e),
            }
        }
        ("POST", "/api/train") => {
            if req.body.is_empty() || req.body.len() > MAX_UPLOAD_BYTES {
                return Response::err(400, "training text required (64 MiB max)");
            }
            let _ = fs::create_dir_all(&config.data_dir);
            let path = config.data_dir.join("train-inbox.txt");
            let mut f = match fs::OpenOptions::new().create(true).append(true).open(&path) {
                Ok(f) => f,
                Err(e) => return Response::err(500, &format!("train inbox: {e}")),
            };
            let _ = f.write_all(&req.body);
            let _ = f.write_all(b"\n");
            Response::json(
                200,
                format!(
                    "{{\"queued_bytes\":{},\"note\":\"appended to train-inbox.txt; \
                     qq train consumes it — dashboard does not train by itself\"}}",
                    req.body.len()
                ),
            )
        }
        ("GET", "/api/dreams") => Response::json(
            200,
            format!(
                "{{\"dreams\":\"{}\"}}",
                json_escape(&read_data_file(&config.data_dir, "dreams.txt"))
            ),
        ),
        ("GET", "/api/diary") => Response::json(
            200,
            format!(
                "{{\"diary\":\"{}\"}}",
                json_escape(&read_data_file(&config.data_dir, "diary.txt"))
            ),
        ),
        ("GET", "/api/host") => Response::json(
            200,
            format!(
                "{{\"service\":\"libqq-dashboard\",\"version\":\"{}\",\"os\":\"{}\",\
                 \"arch\":\"{}\",\"bind\":\"{}\",\"port\":{},\"data_dir\":\"{}\",\
                 \"termux_hosting\":\"{}\"}}",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH,
                json_escape(&config.bind),
                config.port,
                json_escape(&config.data_dir.to_string_lossy()),
                json_escape(TERMUX_HOSTING)
            ),
        ),
        ("GET", "/api/settings") => Response::json(
            200,
            format!(
                "{{\"tools\":\"{}\",\"tools_hint\":\"{}\",\
                 \"env_installer_enabled\":{},\"env_bundled_by_default\":false,\
                 \"qq_endpoint\":\"{}\",\"stream_consent_enabled\":{},\
                 \"webtek_url\":\"{}\"}}",
                config.tools.as_str(),
                json_escape(config.tools.install_hint()),
                config.env_installer_enabled,
                json_escape(&config.qq_endpoint),
                config.stream_consent_enabled,
                json_escape(&config.webtek_url)
            ),
        ),
        ("POST", "/api/settings/tools") => {
            let body = String::from_utf8_lossy(&req.body);
            match json_field(&body, "tools").and_then(|t| ToolsChoice::parse(&t)) {
                Some(choice) => {
                    state.config.lock().unwrap().tools = choice;
                    Response::json(200, format!("{{\"tools\":\"{}\"}}", choice.as_str()))
                }
                None => Response::err(400, "tools must be bundled, termux, or system"),
            }
        }
        ("GET", "/api/env/plan") => {
            let distro = params
                .get("distro")
                .and_then(|d| EnvDistro::parse(d))
                .unwrap_or(EnvDistro::Alpine);
            let arch = params.get("arch").map(|s| s.as_str()).unwrap_or("aarch64");
            let version = params.get("version").map(|s| s.as_str()).unwrap_or("3.22.2");
            match env_plan(distro, arch, version) {
                Ok(plan) => Response::json(
                    200,
                    format!(
                        "{{\"url\":\"{}\",\"checksum_url\":\"{}\",\"checksum\":\"{}\",\
                         \"bundled_by_default\":false,\"installer_enabled\":{},\
                         \"note\":\"plan only — nothing downloaded; enable installer + confirm URL + verify checksum before unpacking\"}}",
                        json_escape(&plan.url),
                        json_escape(&plan.checksum_url),
                        plan.checksum_kind,
                        config.env_installer_enabled
                    ),
                ),
                Err(e) => Response::err(400, &e),
            }
        }
        ("GET", "/api/stream/ffmpeg-command") => {
            let platform = params.get("platform").map(|s| s.as_str()).unwrap_or("linux-x11");
            let target = params
                .get("target")
                .map(|s| s.as_str())
                .unwrap_or("udp://127.0.0.1:8899");
            match ffmpeg_stream_command(config.tools, platform, target) {
                Ok(argv) => {
                    let items: Vec<String> =
                        argv.iter().map(|a| format!("\"{}\"", json_escape(a))).collect();
                    Response::json(
                        200,
                        format!(
                            "{{\"argv\":[{}],\"note\":\"scaffold: host runs this only with OS screen-capture permission\"}}",
                            items.join(",")
                        ),
                    )
                }
                Err(e) => Response::err(400, &e),
            }
        }
        ("GET", "/api/stream/screen") => {
            if !config.stream_consent_enabled {
                Response::err(
                    403,
                    "screen streaming consent is off (Settings, off by default). No capture happens without it + OS permission.",
                )
            } else {
                Response::err(
                    409,
                    "no stream running: POST /api/stream/start with consent:true first, then GET this endpoint for MJPEG",
                )
            }
        }
        // ---- chat / qq proxy -------------------------------------------
        ("POST", "/api/chat") => {
            // Non-streaming chat: proxy to qq POST /api/say. Streaming
            // twin is /api/chat/stream (relayed live in serve()).
            let body = String::from_utf8_lossy(&req.body).into_owned();
            let text = json_field(&body, "text").unwrap_or_default();
            if text.trim().is_empty() {
                return Response::err(400, "text required");
            }
            match qq_call(&config, "POST", "/api/say", Some(&body)) {
                Ok((status, resp)) => {
                    if status == 200 {
                        *state.chat_count.lock().unwrap() += 1;
                    }
                    Response::json(status, resp)
                }
                Err(e) => Response::err(502, &e),
            }
        }
        ("GET", "/api/qq/stats") => match qq_call(&config, "GET", "/api/stats", None) {
            Ok((status, resp)) => Response::json(status, resp),
            Err(e) => Response::err(502, &e),
        },
        ("GET", "/api/qq/health") => match qq_call(&config, "GET", "/api/stats", None) {
            Ok((status, _)) => Response::json(
                200,
                format!(
                    "{{\"qq_endpoint\":\"{}\",\"reachable\":{},\"qq_status\":{}}}",
                    json_escape(&config.qq_endpoint),
                    status == 200,
                    status
                ),
            ),
            Err(e) => Response::json(
                200,
                format!(
                    "{{\"qq_endpoint\":\"{}\",\"reachable\":false,\"error\":\"{}\"}}",
                    json_escape(&config.qq_endpoint),
                    json_escape(&e)
                ),
            ),
        },
        ("POST", "/api/settings/qq") => {
            let body = String::from_utf8_lossy(&req.body);
            let endpoint = json_field(&body, "qq_endpoint").unwrap_or_default();
            match qq_proxy::parse_http_endpoint(&endpoint) {
                Ok(_) => {
                    state.config.lock().unwrap().qq_endpoint = endpoint.clone();
                    Response::json(
                        200,
                        format!("{{\"qq_endpoint\":\"{}\"}}", json_escape(&endpoint)),
                    )
                }
                Err(e) => Response::err(400, &e),
            }
        }
        // ---- training management ---------------------------------------
        ("GET", "/api/train/inbox") => {
            let path = config.data_dir.join("train-inbox.txt");
            let text = fs::read_to_string(&path).unwrap_or_default();
            let preview: String = text.chars().take(2000).collect();
            Response::json(
                200,
                format!(
                    "{{\"bytes\":{},\"lines\":{},\"preview\":\"{}\"}}",
                    text.len(),
                    text.lines().count(),
                    json_escape(&preview)
                ),
            )
        }
        ("POST", "/api/train/forward") => {
            // Send the queued inbox to qq's real trainer, then clear it
            // only on success. qq enforces its own RAM/session caps and
            // answers 429 when busy — relayed honestly.
            let path = config.data_dir.join("train-inbox.txt");
            let text = fs::read_to_string(&path).unwrap_or_default();
            if text.trim().is_empty() {
                return Response::err(400, "train inbox is empty");
            }
            match qq_call(&config, "POST", "/api/train", Some(&text)) {
                Ok((200, resp)) => {
                    let _ = fs::write(&path, "");
                    Response::json(200, resp)
                }
                Ok((status, resp)) => Response::json(status, resp),
                Err(e) => Response::err(502, &e),
            }
        }
        ("GET", "/api/train/status") => match qq_call(&config, "GET", "/api/train/status", None) {
            Ok((status, resp)) => Response::json(status, resp),
            Err(e) => Response::err(502, &e),
        },
        ("POST", "/api/train/cancel") => {
            match qq_call(&config, "POST", "/api/train/cancel", Some("{}")) {
                Ok((status, resp)) => Response::json(status, resp),
                Err(e) => Response::err(502, &e),
            }
        }
        // ---- device commands + workload jobs ---------------------------
        ("GET", "/api/commands") => {
            Response::json(200, items_json("commands", &state.queues.list("command")))
        }
        ("POST", "/api/commands") => {
            let body = String::from_utf8_lossy(&req.body);
            let target = json_field(&body, "device").unwrap_or_default();
            let kind = json_field(&body, "kind").unwrap_or_default();
            let payload = json_field(&body, "payload").unwrap_or_default();
            match state.queues.enqueue("command", &target, &kind, &payload) {
                Ok(item) => Response::json(200, item_json(&item)),
                Err(e) => Response::err(400, &e),
            }
        }
        ("POST", "/api/commands/claim") => {
            let body = String::from_utf8_lossy(&req.body);
            let device = json_field(&body, "device").unwrap_or_default();
            touch_device(state, &device);
            match state.queues.claim("command", &device) {
                Some(item) => Response::json(200, item_json(&item)),
                None => Response::json(200, "{\"command\":null}".into()),
            }
        }
        ("POST", "/api/commands/ack") => ack_item(state, &req.body, "command"),
        ("GET", "/api/jobs") => {
            Response::json(200, items_json("jobs", &state.queues.list("job")))
        }
        ("POST", "/api/jobs") => {
            let body = String::from_utf8_lossy(&req.body);
            let target = json_field(&body, "device").unwrap_or_default();
            let kind = json_field(&body, "kind").unwrap_or_default();
            let payload = json_field(&body, "payload").unwrap_or_default();
            match state.queues.enqueue("job", &target, &kind, &payload) {
                Ok(item) => Response::json(200, item_json(&item)),
                Err(e) => Response::err(400, &e),
            }
        }
        ("POST", "/api/jobs/claim") => {
            let body = String::from_utf8_lossy(&req.body);
            let device = json_field(&body, "device").unwrap_or_default();
            touch_device(state, &device);
            match state.queues.claim("job", &device) {
                Some(item) => Response::json(200, item_json(&item)),
                None => Response::json(200, "{\"job\":null}".into()),
            }
        }
        ("POST", "/api/jobs/ack") => ack_item(state, &req.body, "job"),
        // ---- statistics graph ------------------------------------------
        ("GET", "/api/stats/history") => {
            let samples = state.stats_samples.lock().unwrap();
            let items: Vec<String> = samples
                .iter()
                .map(|(t, d, sb, tb, jd)| {
                    format!(
                        "{{\"unix\":{t},\"devices\":{d},\"shared_bytes\":{sb},\"train_bytes\":{tb},\"jobs_done\":{jd}}}"
                    )
                })
                .collect();
            Response::json(200, format!("{{\"samples\":[{}]}}", items.join(",")))
        }
        ("GET", "/api/stats.svg") => Response {
            status: 200,
            content_type: "image/svg+xml",
            body: stats_svg(state, &config).into_bytes(),
            download_name: None,
        },
        // ---- tools / env / webtek --------------------------------------
        ("GET", "/api/tools") => {
            let items: Vec<String> = env_install::detect_tools(config.tools)
                .iter()
                .map(|t| {
                    format!(
                        "{{\"name\":\"{}\",\"resolved\":\"{}\",\"found\":{},\"version\":\"{}\"}}",
                        t.name,
                        json_escape(&t.resolved),
                        t.found,
                        json_escape(&t.version)
                    )
                })
                .collect();
            Response::json(
                200,
                format!(
                    "{{\"choice\":\"{}\",\"tools\":[{}]}}",
                    config.tools.as_str(),
                    items.join(",")
                ),
            )
        }
        ("GET", "/api/env/status") => {
            Response::json(200, env_install::env_status(&config))
        }
        ("POST", "/api/env/install") => {
            let body = String::from_utf8_lossy(&req.body);
            let distro = json_field(&body, "distro")
                .and_then(|d| EnvDistro::parse(&d))
                .unwrap_or(EnvDistro::Alpine);
            let arch = json_field(&body, "arch").unwrap_or_else(|| "aarch64".into());
            let version = json_field(&body, "version").unwrap_or_else(|| "3.22.2".into());
            let confirmed = body.contains("\"confirm\":true") || body.contains("\"confirm\": true");
            match env_install::install_env(&config, distro, &arch, &version, confirmed) {
                Ok(r) => Response::json(
                    200,
                    format!(
                        "{{\"installed\":\"{}\",\"bytes\":{},\"sha256\":\"{}\",\"entries\":{},\"url\":\"{}\"}}",
                        json_escape(&r.dest.to_string_lossy()),
                        r.bytes,
                        r.sha256,
                        r.entries,
                        json_escape(&r.plan.url)
                    ),
                ),
                Err(e) => Response::err(400, &e),
            }
        }
        ("POST", "/api/settings/env") => {
            let body = String::from_utf8_lossy(&req.body);
            let enabled = body.contains("\"enabled\":true") || body.contains("\"enabled\": true");
            state.config.lock().unwrap().env_installer_enabled = enabled;
            Response::json(200, format!("{{\"env_installer_enabled\":{enabled}}}"))
        }
        ("GET", "/api/webtek/status") => Response::json(
            200,
            format!(
                "{{\"configured\":{},\"base_url\":\"{}\",\"token_set\":{},\
                 \"note\":\"WebTek server is deliberately last (docs/WEBTEK.md); client is real, local-first works without it\"}}",
                !config.webtek_url.is_empty(),
                json_escape(&config.webtek_url),
                !config.webtek_token.is_empty()
            ),
        ),
        ("POST", "/api/settings/webtek") => {
            let body = String::from_utf8_lossy(&req.body);
            let url = json_field(&body, "webtek_url").unwrap_or_default();
            if !url.is_empty()
                && webtek::HttpTransport::new(&url, "placeholder-for-validation").is_err()
            {
                return Response::err(400, "webtek_url must be https:// (http only localhost)");
            }
            state.config.lock().unwrap().webtek_url = url.clone();
            Response::json(200, format!("{{\"webtek_url\":\"{}\"}}", json_escape(&url)))
        }
        ("GET", "/api/webtek/me") => webtek_call(&config, |c| c.me()),
        ("GET", "/api/webtek/devices") => webtek_call(&config, |c| c.devices()),
        ("POST", "/api/webtek/devices/register") => {
            let body = String::from_utf8_lossy(&req.body).into_owned();
            let name = json_field(&body, "name").unwrap_or_default();
            let kind = json_field(&body, "kind").unwrap_or_else(|| "unknown".into());
            if name.trim().is_empty() {
                return Response::err(400, "name required");
            }
            webtek_call(&config, |c| c.register_device(&name, &kind))
        }
        ("GET", "/api/sync/plan") => {
            // Local manifest + diff vs WebTek when configured; without a
            // server, still shows the real local manifest honestly.
            let local = webtek::local_manifest(&config.data_dir);
            if config.webtek_url.is_empty() || config.webtek_token.is_empty() {
                return Response::json(
                    200,
                    format!(
                        "{{\"webtek_configured\":false,\"local\":{}}}",
                        webtek::manifest_json(&local)
                    ),
                );
            }
            webtek_call(&config, |c| c.sync_plan(&local))
        }
        // ---- models (sideloaded GGUF list + path fit check) ------------
        ("GET", "/api/models") => {
            let ram = match params.get("ram_bytes").and_then(|v| v.parse::<u64>().ok()) {
                Some(bytes) if bytes > 0 => models::RamInfo::from_override(bytes),
                _ => models::host_ram(),
            };
            let dir = models::resolve_models_dir(&config.data_dir, config.models_dir.as_deref());
            Response::json(200, models::models_json(&dir, &ram))
        }
        ("POST", "/api/models/check") => {
            let body = String::from_utf8_lossy(&req.body).into_owned();
            let path = json_field(&body, "path").unwrap_or_default();
            let ram = match json_u64_field(&body, "ram_bytes") {
                Some(bytes) if bytes > 0 => models::RamInfo::from_override(bytes),
                _ => models::host_ram(),
            };
            match models::check_path(&config.data_dir, &path, &ram) {
                Ok(check) => Response::json(200, models::check_json(&check, &ram)),
                Err((status, msg)) => Response::err(status, &msg),
            }
        }
        // ---- screen stream control -------------------------------------
        ("POST", "/api/settings/stream-consent") => {
            let body = String::from_utf8_lossy(&req.body);
            let enabled = body.contains("\"enabled\":true") || body.contains("\"enabled\": true");
            state.config.lock().unwrap().stream_consent_enabled = enabled;
            if !enabled {
                stop_stream(state);
            }
            Response::json(200, format!("{{\"stream_consent_enabled\":{enabled}}}"))
        }
        ("POST", "/api/stream/start") => {
            if !config.stream_consent_enabled {
                return Response::err(
                    403,
                    "screen streaming consent is off (Settings). It is off by default and never bypasses OS capture permission.",
                );
            }
            let body = String::from_utf8_lossy(&req.body);
            if !(body.contains("\"consent\":true") || body.contains("\"consent\": true")) {
                return Response::err(403, "explicit consent:true required to start capture");
            }
            let platform = json_field(&body, "platform").unwrap_or_else(|| "linux-x11".into());
            match ffmpeg_mjpeg_command(config.tools, &platform) {
                Ok(argv) => {
                    stop_stream(state);
                    match std::process::Command::new(&argv[0])
                        .args(&argv[1..])
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                    {
                        Ok(child) => {
                            *state.stream_child.lock().unwrap() = Some(child);
                            Response::json(
                                200,
                                "{\"streaming\":true,\"viewer\":\"GET /api/stream/screen (MJPEG, token header)\"}".into(),
                            )
                        }
                        Err(e) => Response::err(
                            500,
                            &format!("ffmpeg could not start ({e}). Is it installed and is a display available?"),
                        ),
                    }
                }
                Err(e) => Response::err(400, &e),
            }
        }
        ("POST", "/api/stream/stop") => {
            stop_stream(state);
            Response::json(200, "{\"streaming\":false}".into())
        }
        ("GET", "/api/stream/status") => {
            let mut guard = state.stream_child.lock().unwrap();
            let running = match guard.as_mut() {
                Some(child) => matches!(child.try_wait(), Ok(None)),
                None => false,
            };
            if !running {
                *guard = None;
            }
            Response::json(
                200,
                format!(
                    "{{\"consent_enabled\":{},\"streaming\":{running}}}",
                    config.stream_consent_enabled
                ),
            )
        }
        _ => Response::err(404, "not found"),
    }
}


// ---------------------------------------------------------- proxy helpers

/// Call the qq host. Token header X-Qq-Token (qq's contract, verified in
/// qq/src/serve.rs). Returns (status, body text).
pub fn qq_call(
    config: &Config,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    let ep = qq_proxy::parse_http_endpoint(&config.qq_endpoint)?;
    let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    if !config.qq_token.is_empty() {
        headers.push(("X-Qq-Token".to_string(), config.qq_token.clone()));
    }
    let resp = qq_proxy::request(&ep, method, path, &headers, body.unwrap_or("").as_bytes())?;
    Ok((resp.status, String::from_utf8_lossy(&resp.body).into_owned()))
}

fn webtek_call<F>(config: &Config, f: F) -> Response
where
    F: FnOnce(&webtek::WebTekClient<webtek::HttpTransport>) -> Result<String, String>,
{
    if config.webtek_url.is_empty() {
        return Response::err(
            400,
            "WebTek not configured (Settings: base URL + QUMI_WEBTEK_TOKEN env). Local-first Qumi works without it.",
        );
    }
    match webtek::HttpTransport::new(&config.webtek_url, &config.webtek_token) {
        Ok(transport) => {
            let client = webtek::WebTekClient { transport };
            match f(&client) {
                Ok(body) => Response::json(200, body),
                Err(e) => Response::err(502, &e),
            }
        }
        Err(e) => Response::err(400, &e),
    }
}

fn touch_device(state: &State, name: &str) {
    if name.trim().is_empty() {
        return;
    }
    let mut devices = state.devices.lock().unwrap();
    if let Some(d) = devices.iter_mut().find(|d| d.name == name) {
        d.last_seen_unix = now_unix();
    } else {
        devices.push(Device {
            name: name.to_string(),
            kind: "unknown".into(),
            last_seen_unix: now_unix(),
        });
    }
}

fn item_json(i: &jobs::Item) -> String {
    format!(
        "{{\"id\":{},\"queue\":\"{}\",\"device\":\"{}\",\"kind\":\"{}\",\"payload\":\"{}\",\
         \"status\":\"{}\",\"claimed_by\":\"{}\",\"result\":\"{}\",\"created_unix\":{},\"updated_unix\":{}}}",
        i.id,
        json_escape(&i.queue),
        json_escape(&i.target),
        json_escape(&i.kind),
        json_escape(&i.payload),
        json_escape(&i.status),
        json_escape(&i.claimed_by),
        json_escape(&i.result),
        i.created_unix,
        i.updated_unix
    )
}

fn items_json(key: &str, items: &[jobs::Item]) -> String {
    let inner: Vec<String> = items.iter().map(item_json).collect();
    format!("{{\"{key}\":[{}]}}", inner.join(","))
}

fn ack_item(state: &State, body: &[u8], queue: &str) -> Response {
    let body = String::from_utf8_lossy(body);
    // id is numeric in our JSON; extract digits after "id":
    let id: u64 = body
        .split("\"id\"")
        .nth(1)
        .map(|rest| {
            rest.chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
        })
        .and_then(|d| d.parse().ok())
        .unwrap_or(0);
    let device = json_field(&body, "device").unwrap_or_default();
    let ok = body.contains("\"ok\":true") || body.contains("\"ok\": true");
    let result = json_field(&body, "result").unwrap_or_default();
    if id == 0 || device.trim().is_empty() {
        return Response::err(400, "id and device required");
    }
    touch_device(state, &device);
    match state.queues.ack(queue, id, &device, ok, &result) {
        Ok(item) => Response::json(200, item_json(&item)),
        Err(e) => Response::err(400, &e),
    }
}

fn stop_stream(state: &State) {
    if let Some(mut child) = state.stream_child.lock().unwrap().take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Real-data bar chart as SVG (devices/files/jobs/commands/chats/train).
fn stats_svg(state: &State, config: &Config) -> String {
    let files = list_files(&config.share_dir);
    let shared_bytes: u64 = files.iter().map(|f| f.1).sum();
    let train_bytes = fs::metadata(config.data_dir.join("train-inbox.txt"))
        .map(|m| m.len())
        .unwrap_or(0);
    let (cmd_open, cmd_done, job_open, job_done) = state.queues.counts();
    let rows: [(&str, u64); 7] = [
        ("devices", state.devices.lock().unwrap().len() as u64),
        ("shared files", files.len() as u64),
        ("shared bytes", shared_bytes),
        ("train inbox bytes", train_bytes),
        ("commands open/done", (cmd_open + cmd_done) as u64),
        ("jobs open/done", (job_open + job_done) as u64),
        ("chats via dashboard", *state.chat_count.lock().unwrap()),
    ];
    let max = rows.iter().map(|r| r.1).max().unwrap_or(1).max(1) as f64;
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"640\" height=\"260\" role=\"img\" aria-label=\"Qumi dashboard statistics\">",
    );
    svg.push_str("<defs><linearGradient id=\"g\" x1=\"0\" x2=\"1\"><stop offset=\"0\" stop-color=\"#5db9f5\"/><stop offset=\"1\" stop-color=\"#ff8f4d\"/></linearGradient></defs>");
    for (i, (label, value)) in rows.iter().enumerate() {
        let y = 16 + i * 34;
        let w = (*value as f64 / max * 360.0).max(if *value > 0 { 4.0 } else { 0.0 });
        svg.push_str(&format!(
            "<text x=\"0\" y=\"{}\" font-size=\"13\" fill=\"currentColor\">{label}</text>\
             <rect x=\"170\" y=\"{}\" width=\"{w:.0}\" height=\"20\" rx=\"10\" fill=\"url(#g)\"/>\
             <text x=\"{:.0}\" y=\"{}\" font-size=\"13\" fill=\"currentColor\">{value}</text>",
            y + 15,
            y,
            178.0 + w,
            y + 15
        ));
    }
    svg.push_str("</svg>");
    svg
}


fn parse_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (url_decode(p), q.to_string()),
        None => (url_decode(&target), String::new()),
    };
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if content_length > MAX_UPLOAD_BYTES {
        return Some(Request {
            method,
            path,
            query,
            headers,
            body: vec![0; MAX_UPLOAD_BYTES + 1], // handler returns 413
        });
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Some(Request {
        method,
        path,
        query,
        headers,
        body,
    })
}


fn write_simple(stream: &mut TcpStream, status: u16, ctype: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status} Status\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

/// POST /api/chat/stream: auth, then relay qq's NDJSON think/token/done
/// lines to the browser as they arrive (no buffering to the end).
fn relay_chat_stream(state: &State, req: &Request, stream: &mut TcpStream) {
    let config = state.config.lock().unwrap().clone();
    if !token_matches(&config.token, request_token(&req.headers)) {
        write_simple(stream, 401, "application/json", "{\"error\":\"missing or wrong token\"}");
        return;
    }
    let body = String::from_utf8_lossy(&req.body).into_owned();
    if json_field(&body, "text").map(|t| t.trim().is_empty()).unwrap_or(true) {
        write_simple(stream, 400, "application/json", "{\"error\":\"text required\"}");
        return;
    }
    let ep = match qq_proxy::parse_http_endpoint(&config.qq_endpoint) {
        Ok(ep) => ep,
        Err(e) => {
            write_simple(stream, 502, "application/json",
                &format!("{{\"error\":\"{}\"}}", json_escape(&e)));
            return;
        }
    };
    let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    if !config.qq_token.is_empty() {
        headers.push(("X-Qq-Token".to_string(), config.qq_token.clone()));
    }
    match qq_proxy::request_stream(&ep, "POST", "/api/say/stream", &headers, body.as_bytes()) {
        Ok((status, _ctype, leftover, mut qq)) => {
            let head = format!(
                "HTTP/1.1 {status} Status\r\nContent-Type: application/x-ndjson\r\n\
                 Cache-Control: no-store\r\nX-Accel-Buffering: no\r\nConnection: close\r\n\r\n"
            );
            if stream.write_all(head.as_bytes()).is_err() {
                return;
            }
            if status == 200 {
                *state.chat_count.lock().unwrap() += 1;
            }
            let _ = stream.write_all(&leftover);
            let _ = stream.flush();
            let mut chunk = [0u8; 4096];
            loop {
                match qq.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if stream.write_all(&chunk[..n]).and_then(|_| stream.flush()).is_err() {
                            break;
                        }
                    }
                }
            }
        }
        Err(e) => write_simple(
            stream,
            502,
            "application/json",
            &format!("{{\"error\":\"{}\"}}", json_escape(&e)),
        ),
    }
}

/// GET /api/stream/screen: auth + consent + running ffmpeg, then pipe
/// its MJPEG stdout to the viewer until either side closes.
fn relay_screen_stream(state: &State, req: &Request, stream: &mut TcpStream) {
    let config = state.config.lock().unwrap().clone();
    if !token_matches(&config.token, request_token(&req.headers)) {
        write_simple(stream, 401, "application/json", "{\"error\":\"missing or wrong token\"}");
        return;
    }
    if !config.stream_consent_enabled {
        write_simple(stream, 403, "application/json",
            "{\"error\":\"screen streaming consent is off (Settings, off by default)\"}");
        return;
    }
    let mut guard = state.stream_child.lock().unwrap();
    let Some(child) = guard.as_mut() else {
        write_simple(stream, 409, "application/json",
            "{\"error\":\"no stream running: POST /api/stream/start first\"}");
        return;
    };
    if matches!(child.try_wait(), Ok(Some(_))) {
        *guard = None;
        write_simple(stream, 409, "application/json",
            "{\"error\":\"ffmpeg exited (no display or no capture permission?)\"}");
        return;
    }
    let Some(mut stdout) = child.stdout.take() else {
        write_simple(stream, 409, "application/json",
            "{\"error\":\"stream already has a viewer\"}");
        return;
    };
    drop(guard);
    let head = "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=ffmpeg\r\n\
                Cache-Control: no-store\r\nConnection: close\r\n\r\n";
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let mut chunk = [0u8; 16384];
    loop {
        match stdout.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stream.write_all(&chunk[..n]).and_then(|_| stream.flush()).is_err() {
                    break;
                }
            }
        }
    }
    stop_stream(state);
}

pub fn serve(config: Config) -> std::io::Result<()> {
    if config.token.is_empty() {
        eprintln!(
            "WARNING: no token set (QUMI_DASH_TOKEN) — API will refuse all requests. \
             The static page still loads so you can see why."
        );
    }
    let _ = fs::create_dir_all(&config.share_dir);
    let _ = fs::create_dir_all(&config.data_dir);
    let listener = TcpListener::bind((config.bind.as_str(), config.port))?;
    println!(
        "libqq-dashboard on http://{}:{}/ (bind {} — LAN-visible only if 0.0.0.0)",
        config.bind, config.port, config.bind
    );
    let state = Arc::new(State::new(config));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let state = Arc::clone(&state);
        std::thread::spawn(move || {
            if let Some(req) = parse_request(&mut stream) {
                // Live relays that must not buffer: qq chat token stream
                // and the MJPEG screen viewer.
                if req.method == "POST" && req.path == "/api/chat/stream" {
                    relay_chat_stream(&state, &req, &mut stream);
                    return;
                }
                if req.method == "GET" && req.path == "/api/stream/screen" {
                    relay_screen_stream(&state, &req, &mut stream);
                    return;
                }
                let resp = handle(&state, &req);
                let reason = match resp.status {
                    200 => "OK",
                    400 => "Bad Request",
                    401 => "Unauthorized",
                    404 => "Not Found",
                    413 => "Payload Too Large",
                    500 => "Internal Server Error",
                    501 => "Not Implemented",
                    _ => "Status",
                };
                let mut head = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
                     X-Content-Type-Options: nosniff\r\nConnection: close\r\n",
                    resp.status,
                    reason,
                    resp.content_type,
                    resp.body.len()
                );
                if let Some(name) = &resp.download_name {
                    let safe: String = name
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                        .collect();
                    head.push_str(&format!(
                        "Content-Disposition: attachment; filename=\"{safe}\"\r\n"
                    ));
                }
                head.push_str("\r\n");
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&resp.body);
            }
        });
    }
    Ok(())
}

// ------------------------------------------------------------------ FFI
// cdylib exports so Android/desktop hosts can load libqq_dashboard.so and
// ask what it is before starting the service in-process later.

#[no_mangle]
pub extern "C" fn qq_dashboard_default_port() -> u16 {
    DEFAULT_PORT
}

#[no_mangle]
pub extern "C" fn qq_dashboard_section_count() -> usize {
    SECTIONS.len()
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    pub fn test_tmp_root() -> PathBuf {
        std::env::var_os("CARGO_TARGET_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
    }

    fn test_state() -> (State, PathBuf) {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = test_tmp_root().join(format!("qq-dash-test-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let config = Config {
            token: "test-token-123".into(),
            data_dir: dir.join("data"),
            share_dir: dir.join("share"),
            ..Config::default()
        };
        fs::create_dir_all(&config.share_dir).unwrap();
        fs::create_dir_all(&config.data_dir).unwrap();
        (State::new(config), dir)
    }

    fn req(method: &str, path: &str, token: Option<&str>, body: &[u8]) -> Request {
        let (path, query) = match path.split_once('?') {
            Some((p, q)) => (p.to_string(), q.to_string()),
            None => (path.to_string(), String::new()),
        };
        let mut headers = BTreeMap::new();
        if let Some(t) = token {
            headers.insert("x-qumi-token".to_string(), t.to_string());
        }
        Request {
            method: method.into(),
            path,
            query,
            headers,
            body: body.to_vec(),
        }
    }

    #[test]
    fn ten_sections_in_order() {
        assert_eq!(SECTIONS.len(), 10);
        assert_eq!(SECTIONS[0], "Connected Devices");
        assert_eq!(SECTIONS[8], "Models");
        assert_eq!(SECTIONS[9], "My Host");
    }

    #[test]
    fn models_endpoints_require_token_and_report_fit() {
        let (state, dir) = test_state();
        // No token: both model routes refuse, like every API route.
        assert_eq!(handle(&state, &req("GET", "/api/models", None, b"")).status, 401);
        assert_eq!(
            handle(&state, &req("POST", "/api/models/check", None, br#"{"path":"x.gguf"}"#)).status,
            401
        );
        // Seed a registry entry under the derived qq layout.
        let models_dir = dir.join("data").join("qq.agent").join("models");
        let entry = models_dir.join("tiny-test");
        fs::create_dir_all(&entry).unwrap();
        // Minimal GGUF: magic, v3, 0 tensors, 1 metadata (architecture).
        let mut gguf = b"GGUF".to_vec();
        gguf.extend_from_slice(&3u32.to_le_bytes());
        gguf.extend_from_slice(&0u64.to_le_bytes());
        gguf.extend_from_slice(&1u64.to_le_bytes());
        let key = "general.architecture";
        gguf.extend_from_slice(&(key.len() as u64).to_le_bytes());
        gguf.extend_from_slice(key.as_bytes());
        gguf.extend_from_slice(&8u32.to_le_bytes());
        gguf.extend_from_slice(&5u64.to_le_bytes());
        gguf.extend_from_slice(b"llama");
        fs::write(entry.join("tiny.gguf"), &gguf).unwrap();
        fs::write(
            entry.join("model.txt"),
            format!(
                "name=tiny-test\nsource=local:tiny.gguf\nfile=tiny.gguf\nbytes={}\ncompressed=false\nlicense=\n",
                gguf.len()
            ),
        )
        .unwrap();
        let t = Some("test-token-123");
        let resp = handle(
            &state,
            &req("GET", "/api/models?ram_bytes=4294967296", t, b""),
        );
        assert_eq!(resp.status, 200);
        let body = String::from_utf8_lossy(&resp.body).into_owned();
        assert!(body.contains("\"name\":\"tiny-test\""), "{body}");
        assert!(body.contains("\"architecture\":\"llama\""), "{body}");
        assert!(body.contains("\"fit\":\"Ok\""), "{body}");
        // Path check against a tiny RAM override: TooMuch, honestly.
        fs::write(dir.join("data").join("candidate.gguf"), &gguf).unwrap();
        let resp = handle(
            &state,
            &req(
                "POST",
                "/api/models/check",
                t,
                br#"{"path":"candidate.gguf","ram_bytes":1048576}"#,
            ),
        );
        assert_eq!(resp.status, 200);
        let body = String::from_utf8_lossy(&resp.body).into_owned();
        assert!(body.contains("\"fit\":\"TooMuch\""), "{body}");
        // Missing / non-GGUF paths are named errors, not fake facts.
        let resp = handle(
            &state,
            &req("POST", "/api/models/check", t, br#"{"path":"nope.gguf"}"#),
        );
        assert_eq!(resp.status, 404);
        let resp = handle(
            &state,
            &req("POST", "/api/models/check", t, br#"{"path":"notes.txt"}"#),
        );
        assert_eq!(resp.status, 400);
    }

    #[test]
    fn token_auth_fails_closed() {
        assert!(token_matches("abc", "abc"));
        assert!(!token_matches("abc", "abd"));
        assert!(!token_matches("abc", "abcd"));
        assert!(!token_matches("", ""));
        assert!(!token_matches("", "anything"));
    }

    #[test]
    fn traversal_rejected() {
        let root = Path::new("/tmp/share");
        for bad in ["../secret", "a/../../secret", "/etc/passwd", "", "a\0b"] {
            assert!(safe_join(root, bad).is_err(), "should reject {bad:?}");
        }
        assert!(safe_join(root, "notes/hello.txt").is_ok());
        assert!(safe_join(root, "./hello.txt").is_ok());
    }

    #[test]
    fn api_requires_token_but_shell_loads() {
        let (state, _dir) = test_state();
        assert_eq!(handle(&state, &req("GET", "/", None, b"")).status, 200);
        assert_eq!(handle(&state, &req("GET", "/api/files", None, b"")).status, 401);
        assert_eq!(
            handle(&state, &req("GET", "/api/files", Some("wrong"), b"")).status,
            401
        );
        assert_eq!(
            handle(&state, &req("GET", "/api/files", Some("test-token-123"), b"")).status,
            200
        );
    }

    #[test]
    fn upload_download_roundtrip_and_traversal_blocked() {
        let (state, _dir) = test_state();
        let t = Some("test-token-123");
        let up = handle(
            &state,
            &req("POST", "/api/files/upload?path=sub%2Fhello.txt", t, b"hello qumi"),
        );
        assert_eq!(up.status, 200);
        let down = handle(
            &state,
            &req("GET", "/api/files/download?path=sub%2Fhello.txt", t, b""),
        );
        assert_eq!(down.status, 200);
        assert_eq!(down.body, b"hello qumi");
        let evil = handle(
            &state,
            &req("GET", "/api/files/download?path=..%2F..%2Fetc%2Fpasswd", t, b""),
        );
        assert_eq!(evil.status, 400);
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(verify_sha256(
            b"abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        ));
        assert!(!verify_sha256(b"abc", "00".repeat(32).as_str()));
    }

    #[test]
    fn env_plan_official_mirrors_only() {
        let plan = env_plan(EnvDistro::Alpine, "aarch64", "3.22.2").unwrap();
        assert!(plan.url.starts_with("https://dl-cdn.alpinelinux.org/alpine/v3.22/"));
        assert!(plan.checksum_url.ends_with(".tar.gz.sha256"));
        assert!(!plan.bundled_by_default);
        let tc = env_plan(EnvDistro::TinyCore, "x86_64", "16.0").unwrap();
        assert!(tc.url.starts_with("https://tinycorelinux.net/16.x/"));
        assert!(env_plan(EnvDistro::Alpine, "aarch64", "../../etc").is_err());
        assert!(env_plan(EnvDistro::Alpine, "sparc", "3.22.2").is_err());
        assert!(!url_host_allowed(
            "https://dl-cdn.alpinelinux.org.evil.example/x",
            EnvDistro::Alpine.official_hosts()
        ));
        assert!(!url_host_allowed(
            "http://dl-cdn.alpinelinux.org/x",
            EnvDistro::Alpine.official_hosts()
        ));
    }

    #[test]
    fn env_gate_off_by_default() {
        let config = Config::default();
        assert!(!config.env_installer_enabled);
        assert!(env_install_gate(&config, true).is_err());
        let mut on = Config::default();
        on.env_installer_enabled = true;
        assert!(env_install_gate(&on, false).is_err());
        assert!(env_install_gate(&on, true).is_ok());
    }

    #[test]
    fn ffmpeg_command_is_argv_not_shell() {
        let argv = ffmpeg_stream_command(ToolsChoice::Termux, "linux-x11", "udp://127.0.0.1:8899").unwrap();
        assert!(argv[0].contains("com.termux"));
        assert!(argv.iter().any(|a| a == "x11grab"));
        assert!(ffmpeg_stream_command(ToolsChoice::System, "android-termux", "udp://x:1").is_err());
        assert!(ffmpeg_stream_command(ToolsChoice::System, "linux-x11", "udp://x;rm -rf /").is_err());
    }

    #[test]
    fn config_kv_roundtrip_without_token_leak() {
        let c = Config::from_kv("port=9000\ntools=termux\nenv_installer_enabled=true\ntoken=secret\n");
        assert_eq!(c.port, 9000);
        assert_eq!(c.tools, ToolsChoice::Termux);
        assert!(c.env_installer_enabled);
        assert!(!c.to_kv().contains("secret"));
    }

    #[test]
    fn screen_stream_consent_gate() {
        let (state, _dir) = test_state();
        // Consent off by default: 403, no capture.
        let resp = handle(&state, &req("GET", "/api/stream/screen", Some("test-token-123"), b""));
        assert_eq!(resp.status, 403);
        let resp = handle(
            &state,
            &req("POST", "/api/stream/start", Some("test-token-123"),
                 br#"{"platform":"linux-x11","consent":true}"#),
        );
        assert_eq!(resp.status, 403);
        // Consent on but nothing running: honest 409.
        state.config.lock().unwrap().stream_consent_enabled = true;
        let resp = handle(&state, &req("GET", "/api/stream/screen", Some("test-token-123"), b""));
        assert_eq!(resp.status, 409);
        // Android still refused even with consent (no bypass).
        let resp = handle(
            &state,
            &req("POST", "/api/stream/start", Some("test-token-123"),
                 br#"{"platform":"android-termux","consent":true}"#),
        );
        assert_eq!(resp.status, 400);
    }

    #[test]
    fn chat_proxy_to_mock_qq_and_queues_and_stats() {
        // Mock qq host on an ephemeral port speaking qq's contract.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(4) {
                let Ok(mut s) = stream else { continue };
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                let (ctype, body) = if text.contains("/api/say") {
                    assert!(text.contains("x-qq-token: qq-secret") || text.contains("X-Qq-Token: qq-secret"));
                    ("application/json", "{\"reply\":\"hi from her\",\"think\":\"\"}")
                } else if text.contains("/api/train/status") {
                    ("application/json", "{\"running\":false}")
                } else {
                    ("application/json", "{\"chunks\":3}")
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        let (state, _dir) = test_state();
        {
            let mut c = state.config.lock().unwrap();
            c.qq_endpoint = format!("http://127.0.0.1:{port}");
            c.qq_token = "qq-secret".into();
        }
        let t = Some("test-token-123");
        let resp = handle(&state, &req("POST", "/api/chat", t, br#"{"text":"hi"}"#));
        assert_eq!(resp.status, 200);
        assert!(String::from_utf8_lossy(&resp.body).contains("hi from her"));
        let resp = handle(&state, &req("GET", "/api/qq/stats", t, b""));
        assert!(String::from_utf8_lossy(&resp.body).contains("chunks"));
        // Queues through the API: enqueue job, claim, ack.
        let resp = handle(&state, &req("POST", "/api/jobs", t,
            br#"{"kind":"hash_text","payload":"abc"}"#));
        assert_eq!(resp.status, 200);
        let resp = handle(&state, &req("POST", "/api/jobs/claim", t,
            br#"{"device":"laptop"}"#));
        let claimed = String::from_utf8_lossy(&resp.body).into_owned();
        assert!(claimed.contains("hash_text"), "{claimed}");
        let resp = handle(&state, &req("POST", "/api/jobs/ack", t,
            br#"{"id":1,"device":"laptop","ok":true,"result":"ba7816bf"}"#));
        assert_eq!(resp.status, 200);
        // Stats + SVG + history are real data.
        let resp = handle(&state, &req("GET", "/api/stats", t, b""));
        assert!(String::from_utf8_lossy(&resp.body).contains("\"jobs_done\":1"));
        let resp = handle(&state, &req("GET", "/api/stats.svg", t, b""));
        assert!(String::from_utf8_lossy(&resp.body).contains("<svg"));
        let resp = handle(&state, &req("GET", "/api/stats/history", t, b""));
        assert!(String::from_utf8_lossy(&resp.body).contains("samples"));
        // Tools + webtek status shapes.
        let resp = handle(&state, &req("GET", "/api/tools", t, b""));
        assert!(String::from_utf8_lossy(&resp.body).contains("ffmpeg"));
        let resp = handle(&state, &req("GET", "/api/webtek/status", t, b""));
        assert!(String::from_utf8_lossy(&resp.body).contains("\"configured\":false"));
    }
}

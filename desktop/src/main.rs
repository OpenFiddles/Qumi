//! Qumi desktop — std-only real client/host shell (Windows/macOS/Linux).
//!
//! What this is now: a working desktop companion that
//!   * keeps portable `qq.data/` beside the executable (PDF rule),
//!   * talks to a qq host (`qq serve`, default http://127.0.0.1:7777):
//!     streaming chat (NDJSON think/token lines), stats, train-file,
//!   * serves its own local web UI (`--serve`, solid Ember, no Liquid
//!     Glass — glass is Apple-OS-only) that proxies chat to the qq host,
//!   * offers a terminal chat REPL when run interactively,
//!   * stores settings (host, RAM caps, threads) in
//!     `qq.data/desktop-settings.kv` and reports real host RAM where the
//!     OS exposes it (Linux /proc/meminfo, macOS sysctl).
//!
//! What this is NOT: an egui GUI or an embedded brain. egui/eframe is
//! not in the offline crate registry available to this build, so rather
//! than fake a GUI the shell is TUI + web UI, both real. Her brain stays
//! in qq; this app never invents her replies. When eframe is vendored,
//! it slots in behind the `gui` feature using the same client code.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
#[cfg(feature = "gui")]
mod gui;

const DATA_SUBDIRS: &[&str] = &[
    "qq.agent/system/prompt",
    "qq.agent/cache",
    "qq.agent/brain/short_mem",
    "qq.agent/brain/long_mem",
    "qq.agent/knowledge",
    "tmp",
];
const DEFAULT_HOST: &str = "http://127.0.0.1:7777";
const DEFAULT_UI_PORT: u16 = 7788;

// --------------------------------------------------------------- settings

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// qq host base URL (http://host:port).
    pub host: String,
    /// Overall RAM cap percent (PDF: 80% default).
    pub ram_cap_percent: u32,
    /// Training RAM percent while talking (PDF: 40%).
    pub train_ram_percent: u32,
    /// CPU threads for background work (0 = auto/all cores).
    pub threads: u32,
    /// Host server locally (spawn hint) vs connect to another device.
    pub mode: String, // "connect" | "host"
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: DEFAULT_HOST.into(),
            ram_cap_percent: 80,
            train_ram_percent: 40,
            threads: 0,
            mode: "connect".into(),
        }
    }
}

impl Settings {
    pub fn from_kv(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let _ = s.set(k.trim(), v.trim());
            }
        }
        s
    }
    pub fn to_kv(&self) -> String {
        format!(
            "# qumi-desktop settings (no tokens in this file, ever)\nhost={}\nram_cap_percent={}\ntrain_ram_percent={}\nthreads={}\nmode={}\n",
            self.host, self.ram_cap_percent, self.train_ram_percent, self.threads, self.mode
        )
    }
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "host" => {
                parse_http_url(value)?;
                self.host = value.trim_end_matches('/').into();
            }
            "ram_cap_percent" => {
                self.ram_cap_percent = parse_percent(value, "ram_cap_percent")?;
            }
            "train_ram_percent" => {
                self.train_ram_percent = parse_percent(value, "train_ram_percent")?;
            }
            "threads" => {
                self.threads = value.parse().map_err(|_| "threads must be a number")?;
            }
            "mode" => {
                if value != "connect" && value != "host" {
                    return Err("mode must be connect or host".into());
                }
                self.mode = value.into();
            }
            other => return Err(format!("unknown setting: {other}")),
        }
        Ok(())
    }
    pub fn load(data_dir: &Path) -> Self {
        fs::read_to_string(data_dir.join("desktop-settings.kv"))
            .map(|t| Self::from_kv(&t))
            .unwrap_or_default()
    }
    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(data_dir)?;
        fs::write(data_dir.join("desktop-settings.kv"), self.to_kv())
    }
    /// RAM budget in MiB for training under the caps, given total RAM.
    pub fn train_budget_mib(&self, total_mib: u64) -> u64 {
        let cap = total_mib * self.ram_cap_percent as u64 / 100;
        let train = total_mib * self.train_ram_percent as u64 / 100;
        cap.min(train)
    }
}

fn parse_percent(v: &str, name: &str) -> Result<u32, String> {
    let n: u32 = v.parse().map_err(|_| format!("{name} must be a number"))?;
    if !(5..=95).contains(&n) {
        return Err(format!("{name} must be 5..=95 (PDF RAM rules; 100% starves the OS)"));
    }
    Ok(n)
}

/// Real total RAM where the OS exposes it; None = honestly unknown.
pub fn total_ram_mib() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let text = fs::read_to_string("/proc/meminfo").ok()?;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
                return Some(kb / 1024);
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        let bytes: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
        Some(bytes / (1024 * 1024))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None // Windows: GlobalMemoryStatusEx needs FFI; not faked.
    }
}

// --------------------------------------------------------------- qq client

pub fn parse_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .trim()
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// host URLs (qq serve is plain HTTP on localhost/LAN; std has no TLS)".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("URL has no host".to_string());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() => (
            h.to_string(),
            p.parse::<u16>().map_err(|_| format!("bad port in URL: {p}"))?,
        ),
        _ => (authority.to_string(), 80),
    };
    Ok((host, port, path))
}

fn qq_token() -> String {
    env::var("QUMI_QQ_TOKEN").unwrap_or_default()
}

fn connect_host(host_url: &str) -> Result<(TcpStream, String), String> {
    let (host, port, _path) = parse_http_url(host_url)?;
    let stream = TcpStream::connect((host.as_str(), port))
        .map_err(|e| format!("cannot reach qq host {host}:{port} ({e}). Is `qq serve` running?"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    Ok((stream, host))
}

fn write_qq_request(
    stream: &mut TcpStream,
    host: &str,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<(), String> {
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    let token = qq_token();
    if !token.is_empty() && !token.contains(['\r', '\n']) {
        head.push_str(&format!("X-Qq-Token: {token}\r\n"));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(body))
        .map_err(|e| format!("write to qq host failed: {e}"))
}

fn read_head(stream: &mut TcpStream) -> Result<(u16, Vec<u8>), String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > 64 * 1024 {
            return Err("qq host response head too large".into());
        }
        let n = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("qq host closed without responding".into());
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let status: u16 = String::from_utf8_lossy(&buf[..header_end])
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("qq host sent a bad status line")?;
    Ok((status, buf[header_end..].to_vec()))
}

pub fn qq_request(
    host_url: &str,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<(u16, String), String> {
    let (mut stream, host) = connect_host(host_url)?;
    write_qq_request(&mut stream, &host, method, path, body)?;
    let (status, mut bytes) = read_head(&mut stream)?;
    let mut chunk = [0u8; 16384];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::new();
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

/// Extract a flat JSON string field (our NDJSON lines are flat).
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
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Stream one chat exchange, calling `on_event(kind, text)` per NDJSON
/// line as it arrives. Returns her final reply.
pub fn chat_stream<F: FnMut(&str, &str)>(
    host_url: &str,
    text: &str,
    mut on_event: F,
) -> Result<String, String> {
    let (mut stream, host) = connect_host(host_url)?;
    let body = format!("{{\"text\":\"{}\"}}", json_escape(text));
    write_qq_request(&mut stream, &host, "POST", "/api/say/stream", body.as_bytes())?;
    let (status, leftover) = read_head(&mut stream)?;
    if status != 200 {
        let mut rest = leftover;
        let _ = stream.read_to_end(&mut rest);
        return Err(format!(
            "qq host answered {status}: {}",
            String::from_utf8_lossy(&rest).chars().take(200).collect::<String>()
        ));
    }
    let mut reply = String::new();
    let mut buf = String::from_utf8_lossy(&leftover).into_owned();
    let mut chunk = [0u8; 4096];
    loop {
        while let Some(nl) = buf.find('\n') {
            let line: String = buf.drain(..=nl).collect();
            handle_ndjson_line(line.trim(), &mut on_event, &mut reply);
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.push_str(&String::from_utf8_lossy(&chunk[..n])),
            Err(e) => return Err(e.to_string()),
        }
    }
    if !buf.trim().is_empty() {
        handle_ndjson_line(buf.trim(), &mut on_event, &mut reply);
    }
    Ok(reply)
}

fn handle_ndjson_line<F: FnMut(&str, &str)>(line: &str, on_event: &mut F, reply: &mut String) {
    if line.is_empty() {
        return;
    }
    match json_field(line, "type").as_deref() {
        Some("think") => on_event("think", &json_field(line, "text").unwrap_or_default()),
        Some("token") => on_event("token", &json_field(line, "text").unwrap_or_default()),
        Some("done") => {
            *reply = json_field(line, "reply").unwrap_or_default();
            on_event("done", reply);
        }
        _ => {
            if let Some(err) = json_field(line, "error") {
                on_event("error", &err);
            }
        }
    }
}

// --------------------------------------------------------------- layout

fn portable_data_dir(exe_path: &Path) -> PathBuf {
    match exe_path.parent() {
        Some(dir) => dir.join("qq.data"),
        None => PathBuf::from("qq.data"),
    }
}

fn init_data_dir(root: &Path) -> std::io::Result<()> {
    for sub in DATA_SUBDIRS {
        fs::create_dir_all(root.join(sub))?;
    }
    Ok(())
}

fn check_host(url: &str) -> Result<String, String> {
    let (status, body) = qq_request(url, "GET", "/api/stats", b"")?;
    if status == 200 {
        Ok(format!("qq host reachable; stats: {}", body.chars().take(300).collect::<String>()))
    } else {
        Err(format!("qq host answered {status} (token needed? set QUMI_QQ_TOKEN)"))
    }
}

// --------------------------------------------------------------- web UI

const UI_HTML: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Qumi Desktop</title>
<style>
body{font-family:system-ui,sans-serif;margin:0;background:#fdf6ee;color:#26221f}
header{background:linear-gradient(90deg,#5db9f5,#ff8f4d);color:#fff;padding:14px 18px}
main{max-width:760px;margin:0 auto;padding:16px}
#log div{margin:8px 0;padding:10px 12px;border-radius:14px;max-width:85%}
.me{background:#5db9f555;margin-left:auto}.her{background:#ff8f4d33}
.think{opacity:.65;font-size:.9em;background:none!important}
form{display:flex;gap:8px}input{flex:1;padding:10px;border-radius:12px;border:1px solid #ccc}
button{padding:10px 16px;border:0;border-radius:12px;background:#ff8f4d;color:#fff;cursor:pointer}
fieldset{border:1px solid #ddd;border-radius:14px;margin-top:18px}
</style></head><body>
<header><h1>Qumi Desktop</h1><p>Solid Ember. She lives on the qq host; this window talks to her.</p></header>
<main>
<div id="log" aria-live="polite"></div>
<form id="chat"><input name="text" placeholder="Talk to Qumi…" autocomplete="off" required><button>Send</button></form>
<fieldset><legend>Settings</legend>
<label>qq host <input id="host" size="30"></label>
<label>RAM cap % <input id="ram" type="number" min="5" max="95"></label>
<label>Train RAM % <input id="trainram" type="number" min="5" max="95"></label>
<label>Threads (0=auto) <input id="threads" type="number" min="0"></label>
<button id="save">Save settings</button>
<pre id="status"></pre></fieldset>
</main>
<script>
const log=document.getElementById('log');
async function loadSettings(){
  const s=await (await fetch('/api/settings')).json();
  host.value=s.host; ram.value=s.ram_cap_percent; trainram.value=s.train_ram_percent; threads.value=s.threads;
  status.textContent=JSON.stringify(s,null,2);
}
save.onclick=async()=>{
  const r=await fetch('/api/settings',{method:'POST',headers:{'Content-Type':'application/json'},
    body:JSON.stringify({host:host.value,ram_cap_percent:+ram.value,train_ram_percent:+trainram.value,threads:+threads.value})});
  status.textContent=await r.text(); loadSettings();
};
chat.onsubmit=async(e)=>{
  e.preventDefault();
  const text=e.target.elements.text.value.trim(); if(!text)return;
  e.target.elements.text.value='';
  const mine=document.createElement('div'); mine.className='me'; mine.textContent=text; log.appendChild(mine);
  const hers=document.createElement('div'); hers.className='her'; hers.textContent='…'; log.appendChild(hers);
  try{
    const res=await fetch('/api/chat/stream',{method:'POST',headers:{'Content-Type':'application/json'},
      body:JSON.stringify({text})});
    const reader=res.body.getReader(), dec=new TextDecoder(); let buf='', acc='';
    for(;;){ const {done,value}=await reader.read(); if(done)break;
      buf+=dec.decode(value,{stream:true}); const lines=buf.split('\n'); buf=lines.pop();
      for(const line of lines){ if(!line.trim())continue; const ev=JSON.parse(line);
        if(ev.type==='token'){acc+=ev.text+' '; hers.textContent=acc;}
        else if(ev.type==='think'){const t=document.createElement('div');t.className='think';t.textContent='💭 '+ev.text;log.appendChild(t);}
        else if(ev.type==='done'&&ev.reply)hers.textContent=ev.reply;
        else if(ev.error)hers.textContent='Error: '+ev.error;
      } }
  }catch(err){ hers.textContent='Could not reach her host: '+err.message; }
};
loadSettings();
</script></body></html>"#;

fn settings_json(s: &Settings) -> String {
    let ram = total_ram_mib();
    format!(
        "{{\"host\":\"{}\",\"ram_cap_percent\":{},\"train_ram_percent\":{},\"threads\":{},\
         \"mode\":\"{}\",\"total_ram_mib\":{},\"train_budget_mib\":{}}}",
        json_escape(&s.host),
        s.ram_cap_percent,
        s.train_ram_percent,
        s.threads,
        s.mode,
        ram.map(|v| v.to_string()).unwrap_or_else(|| "null".into()),
        ram.map(|v| s.train_budget_mib(v).to_string()).unwrap_or_else(|| "null".into())
    )
}

fn serve_ui(data_dir: &Path, bind: &str, port: u16) -> Result<(), String> {
    if bind != "127.0.0.1" && bind != "localhost" && env::var("QUMI_DESKTOP_TOKEN").is_err() {
        return Err(
            "refusing LAN bind without QUMI_DESKTOP_TOKEN (anyone on the network could chat/settings)"
                .into(),
        );
    }
    let listener = TcpListener::bind((bind, port))
        .map_err(|e| format!("cannot bind {bind}:{port}: {e}"))?;
    println!("Qumi Desktop UI on http://{bind}:{port}/ (qq host: {})", Settings::load(data_dir).host);
    let data_dir = data_dir.to_path_buf();
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let data_dir = data_dir.clone();
        std::thread::spawn(move || handle_ui(&data_dir, &mut stream));
    }
    Ok(())
}

fn handle_ui(data_dir: &Path, stream: &mut TcpStream) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
        if buf.len() > 64 * 1024 {
            return;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut parts = head.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    for line in head.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    // Token gate when one is configured (LAN mode).
    if let Ok(expected) = env::var("QUMI_DESKTOP_TOKEN") {
        if !expected.is_empty()
            && headers.get("x-qumi-token").map(|s| s.as_str()) != Some(expected.as_str())
        {
            respond(stream, 401, "application/json", "{\"error\":\"token required (X-Qumi-Token)\"}");
            return;
        }
    }
    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    body.truncate(content_length);
    let settings = Settings::load(data_dir);
    match (method.as_str(), path.as_str()) {
        ("GET", "/") => respond(stream, 200, "text/html; charset=utf-8", UI_HTML),
        ("GET", "/api/settings") => {
            respond(stream, 200, "application/json", &settings_json(&settings))
        }
        ("POST", "/api/settings") => {
            let text = String::from_utf8_lossy(&body).into_owned();
            let mut s = settings;
            let mut apply = |key: &str, val: Option<String>| -> Result<(), String> {
                match val {
                    Some(v) => s.set(key, &v),
                    None => Ok(()),
                }
            };
            let num = |key: &str| -> Option<String> {
                text.split(&format!("\"{key}\""))
                    .nth(1)
                    .map(|r| {
                        r.chars()
                            .skip_while(|c| !c.is_ascii_digit())
                            .take_while(|c| c.is_ascii_digit())
                            .collect()
                    })
                    .filter(|d: &String| !d.is_empty())
            };
            let result = apply("host", json_field(&text, "host"))
                .and_then(|_| apply("ram_cap_percent", num("ram_cap_percent")))
                .and_then(|_| apply("train_ram_percent", num("train_ram_percent")))
                .and_then(|_| apply("threads", num("threads")))
                .and_then(|_| apply("mode", json_field(&text, "mode")));
            match result.and_then(|_| s.save(data_dir).map_err(|e| e.to_string())) {
                Ok(()) => respond(stream, 200, "application/json", &settings_json(&s)),
                Err(e) => respond(
                    stream,
                    400,
                    "application/json",
                    &format!("{{\"error\":\"{}\"}}", json_escape(&e)),
                ),
            }
        }
        ("GET", "/api/stats") => match qq_request(&settings.host, "GET", "/api/stats", b"") {
            Ok((status, resp)) => respond(stream, status, "application/json", &resp),
            Err(e) => respond(stream, 502, "application/json",
                &format!("{{\"error\":\"{}\"}}", json_escape(&e))),
        },
        ("POST", "/api/chat/stream") => {
            // Relay NDJSON live from qq to the browser.
            let text = String::from_utf8_lossy(&body).into_owned();
            let Some(msg) = json_field(&text, "text").filter(|t| !t.trim().is_empty()) else {
                respond(stream, 400, "application/json", "{\"error\":\"text required\"}");
                return;
            };
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\n\
                        Cache-Control: no-store\r\nConnection: close\r\n\r\n";
            if stream.write_all(head.as_bytes()).is_err() {
                return;
            }
            let mut out = stream.try_clone().ok();
            let result = chat_stream(&settings.host, &msg, |kind, text| {
                if let Some(o) = out.as_mut() {
                    let line = if kind == "done" {
                        format!("{{\"type\":\"done\",\"reply\":\"{}\"}}\n", json_escape(text))
                    } else {
                        format!("{{\"type\":\"{kind}\",\"text\":\"{}\"}}\n", json_escape(text))
                    };
                    let _ = o.write_all(line.as_bytes());
                    let _ = o.flush();
                }
            });
            if let Err(e) = result {
                let line = format!("{{\"error\":\"{}\"}}\n", json_escape(&e));
                let _ = stream.write_all(line.as_bytes());
            }
        }
        _ => respond(stream, 404, "application/json", "{\"error\":\"not found\"}"),
    }
}

fn respond(stream: &mut TcpStream, status: u16, ctype: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status} Status\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

// --------------------------------------------------------------- main

fn print_help() {
    println!(
        "qumi-desktop — Qumi desktop shell (TUI + local web UI; egui pending vendored crates)\n\
         \n\
         Usage:\n\
         \x20 qumi-desktop [--data-dir <path>] [--host <url>] <command>\n\
         \n\
         Commands:\n\
         \x20 (none)               interactive terminal chat with the qq host\n\
         \x20 --serve [--port N] [--lan]   local web UI (default 127.0.0.1:{DEFAULT_UI_PORT})\n\
         \x20 --chat \"hi\"          one streaming chat exchange\n\
         \x20 --stats              qq host statistics\n\
         \x20 --train-file <path>  send a text file to qq training (caps apply host-side)\n\
         \x20 --check-host [url]   probe a qq host\n\
         \x20 --settings           show settings + RAM budget\n\
         \x20 --set key=value      set host|ram_cap_percent|train_ram_percent|threads|mode\n\
         \x20 --init               create portable qq.data/ layout\n\
         \x20 --dashboard          where the dashboard lives\n\
         \n\
         Portable: qq.data/ sits beside the executable. Settings persist in\n\
         qq.data/desktop-settings.kv. Tokens come from env only:\n\
         QUMI_QQ_TOKEN (qq host), QUMI_DESKTOP_TOKEN (LAN web UI)."
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return ExitCode::SUCCESS;
    }
    let mut data_dir: Option<PathBuf> = None;
    let mut host_override: Option<String> = None;
    let mut command: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                i += 1;
                data_dir = args.get(i).map(PathBuf::from);
            }
            "--host" => {
                i += 1;
                host_override = args.get(i).cloned();
            }
            other => command.push(other.to_string()),
        }
        i += 1;
    }
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("qumi-desktop"));
    let root = data_dir.unwrap_or_else(|| portable_data_dir(&exe));
    if let Err(e) = init_data_dir(&root) {
        eprintln!("could not create {}: {e}", root.display());
        return ExitCode::FAILURE;
    }
    let mut settings = Settings::load(&root);
    if let Some(host) = host_override {
        if let Err(e) = settings.set("host", &host) {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    }

    let cmd = command.first().map(|s| s.as_str()).unwrap_or("");
    if cmd == "--gui" {
        #[cfg(feature = "gui")]
        {
            return match gui::run(settings.host.clone()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => { eprintln!("gui: {e}"); ExitCode::FAILURE }
            };
        }
        #[cfg(not(feature = "gui"))]
        {
            eprintln!("built without gui feature: cargo run --features gui -- --gui");
            return ExitCode::FAILURE;
        }
    }
    match cmd {
        "--init" => {
            println!("qq.data layout ready at {}", root.display());
            ExitCode::SUCCESS
        }
        "--dashboard" => {
            println!(
                "Dashboard: qq host serves http://<host>/dashboard; the separate \
                 libqq-dashboard service (dashboard/) serves the nine sections. \
                 This app's own UI: qumi-desktop --serve"
            );
            ExitCode::SUCCESS
        }
        "--settings" => {
            println!("{}", settings_json(&settings));
            println!("settings file: {}", root.join("desktop-settings.kv").display());
            ExitCode::SUCCESS
        }
        "--set" => {
            let Some(kv) = command.get(1) else {
                eprintln!("usage: --set key=value");
                return ExitCode::FAILURE;
            };
            let Some((k, v)) = kv.split_once('=') else {
                eprintln!("usage: --set key=value");
                return ExitCode::FAILURE;
            };
            match settings.set(k, v).and_then(|_| settings.save(&root).map_err(|e| e.to_string())) {
                Ok(()) => {
                    println!("{}", settings_json(&settings));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "--check-host" => {
            let url = command.get(1).cloned().unwrap_or_else(|| settings.host.clone());
            match check_host(&url) {
                Ok(msg) => {
                    println!("{url}: {msg}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("host check failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "--stats" => match qq_request(&settings.host, "GET", "/api/stats", b"") {
            Ok((200, body)) => {
                println!("{body}");
                ExitCode::SUCCESS
            }
            Ok((status, body)) => {
                eprintln!("qq host answered {status}: {body}");
                ExitCode::FAILURE
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        "--chat" => {
            let Some(text) = command.get(1) else {
                eprintln!("usage: --chat \"hi\"");
                return ExitCode::FAILURE;
            };
            print!("Qumi: ");
            let _ = std::io::stdout().flush();
            let mut streamed = String::new();
            match chat_stream(&settings.host, text, |kind, t| match kind {
                "think" => println!("\n💭 {t}"),
                "token" => {
                    print!("{t} ");
                    streamed.push_str(t);
                    streamed.push(' ');
                    let _ = std::io::stdout().flush();
                }
                _ => {}
            }) {
                Ok(reply) => {
                    if streamed.trim().is_empty() && !reply.is_empty() {
                        print!("{reply}");
                    }
                    println!();
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("\n{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "--train-file" => {
            let Some(path) = command.get(1) else {
                eprintln!("usage: --train-file <path>");
                return ExitCode::FAILURE;
            };
            match fs::read(path) {
                Ok(bytes) => {
                    println!(
                        "sending {} bytes to qq training (host caps: {}% RAM, budget {:?} MiB)",
                        bytes.len(),
                        settings.train_ram_percent,
                        total_ram_mib().map(|t| settings.train_budget_mib(t))
                    );
                    match qq_request(&settings.host, "POST", "/api/train", &bytes) {
                        Ok((200, body)) => {
                            println!("{body}");
                            ExitCode::SUCCESS
                        }
                        Ok((status, body)) => {
                            eprintln!("qq host answered {status}: {body}");
                            ExitCode::FAILURE
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            ExitCode::FAILURE
                        }
                    }
                }
                Err(e) => {
                    eprintln!("cannot read {path}: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "--serve" => {
            let mut port = DEFAULT_UI_PORT;
            let mut bind = "127.0.0.1";
            let mut j = 1;
            while j < command.len() {
                match command[j].as_str() {
                    "--port" => {
                        j += 1;
                        port = command.get(j).and_then(|p| p.parse().ok()).unwrap_or(port);
                    }
                    "--lan" => bind = "0.0.0.0",
                    other => {
                        eprintln!("unknown --serve option: {other}");
                        return ExitCode::FAILURE;
                    }
                }
                j += 1;
            }
            match serve_ui(&root, bind, port) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "" => {
            // Interactive terminal chat.
            println!("Qumi Desktop — talking to {} (Ctrl-D to leave)", settings.host);
            println!("qq.data: {}", root.display());
            let stdin = std::io::stdin();
            loop {
                print!("You: ");
                let _ = std::io::stdout().flush();
                let mut line = String::new();
                match stdin.lock().read_line(&mut line) {
                    Ok(0) => {
                        println!();
                        return ExitCode::SUCCESS;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("{e}");
                        return ExitCode::FAILURE;
                    }
                }
                let text = line.trim();
                if text.is_empty() {
                    continue;
                }
                if text == "/quit" || text == "/exit" {
                    return ExitCode::SUCCESS;
                }
                print!("Qumi: ");
                let _ = std::io::stdout().flush();
                let mut streamed = String::new();
                match chat_stream(&settings.host, text, |kind, t| match kind {
                    "think" => println!("\n💭 {t}"),
                    "token" => {
                        print!("{t} ");
                        streamed.push_str(t);
                        let _ = std::io::stdout().flush();
                    }
                    _ => {}
                }) {
                    Ok(reply) => {
                        if streamed.is_empty() && !reply.is_empty() {
                            print!("{reply}");
                        }
                        println!();
                    }
                    Err(e) => eprintln!("\n{e}"),
                }
            }
        }
        other => {
            eprintln!("unknown command: {other} (try --help)");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_dir_sits_beside_exe() {
        let exe = Path::new("/some/folder/qumi-desktop.exe");
        assert_eq!(portable_data_dir(exe), PathBuf::from("/some/folder/qq.data"));
    }

    #[test]
    fn parses_http_urls() {
        assert_eq!(
            parse_http_url("http://127.0.0.1:7777").unwrap(),
            ("127.0.0.1".to_string(), 7777, "/".to_string())
        );
        assert!(parse_http_url("https://example.com").is_err());
        assert!(parse_http_url("http://").is_err());
    }

    #[test]
    fn settings_roundtrip_and_ram_rules() {
        let mut s = Settings::default();
        s.set("host", "http://192.168.1.20:7777").unwrap();
        s.set("ram_cap_percent", "80").unwrap();
        assert!(s.set("ram_cap_percent", "100").is_err());
        assert!(s.set("mode", "sideways").is_err());
        let back = Settings::from_kv(&s.to_kv());
        assert_eq!(back, s);
        assert!(!s.to_kv().lines().any(|l| l.starts_with("token")));
        // 8 GiB, caps 80/40 -> train budget is the 40% side.
        assert_eq!(s.train_budget_mib(8192), 8192 * 40 / 100);
    }

    #[test]
    fn init_creates_layout() {
        let root = env::var_os("CARGO_TARGET_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir)
            .join(format!("qumi-desktop-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        init_data_dir(&root).unwrap();
        for sub in DATA_SUBDIRS {
            assert!(root.join(sub).is_dir(), "missing {sub}");
        }
        let s = Settings::default();
        s.save(&root).unwrap();
        assert_eq!(Settings::load(&root), s);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn chat_stream_against_mock_qq() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                assert!(text.contains("/api/say/stream"));
                assert!(text.contains("\"text\":\"hi\""));
                let body = "{\"type\":\"think\",\"text\":\"[fact] hi\"}\n\
                            {\"type\":\"token\",\"text\":\"hello\"}\n\
                            {\"type\":\"done\",\"reply\":\"hello there\"}\n";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nConnection: close\r\n\r\n{body}"
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        let mut events = Vec::new();
        let reply = chat_stream(&format!("http://127.0.0.1:{port}"), "hi", |k, t| {
            events.push((k.to_string(), t.to_string()))
        })
        .unwrap();
        assert_eq!(reply, "hello there");
        assert_eq!(events[0].0, "think");
        assert_eq!(events[1], ("token".into(), "hello".into()));
    }
}

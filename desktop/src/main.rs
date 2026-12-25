//! Qumi desktop — SCAFFOLD (std-only core stub).
//!
//! What this is: the portable-layout and host-connection skeleton for the
//! Windows/macOS/Linux desktop app in Alyshia's PDF plan.
//! What this is NOT: a GUI, a brain, or a server. The egui GUI (chosen in
//! README.md) is feature-gated and not wired up yet; her brain stays in
//! qq, and the dashboard is served by qq's local server at /dashboard.
//! Solid Ember styling when the GUI lands — never Liquid Glass (that is
//! Apple-OS-only, and only where the OS supports it).
//!
//! Portable rule (PDF): the portable app sets up `qq.data/` wherever the
//! .exe / app file is located. An installed build may instead use the
//! OS app-data directory; `--data-dir` overrides either way.

use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// Subdirectories created inside qq.data/, mirroring the PDF file layout.
const DATA_SUBDIRS: &[&str] = &[
    "qq.agent/system/prompt",
    "qq.agent/cache",
    "qq.agent/brain/short_mem",
    "qq.agent/brain/long_mem",
    "qq.agent/knowledge",
    "tmp", // dedicated temp dir for long background operations (PDF)
];

fn print_help() {
    println!(
        "qumi-desktop (scaffold — no GUI yet)\n\
         \n\
         Usage:\n\
         \x20 qumi-desktop [--data-dir <path>] [--init] [--check-host <url>] [--dashboard]\n\
         \n\
         Options:\n\
         \x20 --data-dir <path>   Use <path> instead of qq.data/ beside the executable\n\
         \x20 --init              Create the qq.data/ layout and exit\n\
         \x20 --check-host <url>  Probe a qq host, e.g. http://127.0.0.1:8080 (GET /dashboard)\n\
         \x20 --dashboard         Print the local dashboard URL concept and exit\n\
         \x20 --help              This text\n\
         \n\
         Honest status: scaffold. The egui GUI and embedded qq server are not\n\
         built yet; see desktop/README.md."
    );
}

/// Portable data dir: `qq.data/` beside the executable (PDF rule).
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

/// Minimal http://host[:port][/path] parser — std-only, no URL crate.
/// https is rejected honestly: TLS needs a real crate decision (size
/// budget) and the local dashboard is plain http on the LAN/localhost.
fn parse_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// URLs are supported by this scaffold probe".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() {
        return Err("URL has no host".to_string());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>()
                .map_err(|_| format!("bad port in URL: {p}"))?,
        ),
        None => (authority.to_string(), 80),
    };
    Ok((host, port, path))
}

/// Probe a qq host's /dashboard and report the HTTP status line.
/// This proves reachability only — it does not render the dashboard
/// (that is qq's server + a browser, or the future egui shell).
fn check_host(url: &str) -> Result<String, String> {
    let (host, port, _path) = parse_http_url(url)?;
    let mut stream = TcpStream::connect((host.as_str(), port))
        .map_err(|e| format!("cannot connect to {host}:{port}: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    let request = format!(
        "GET /dashboard HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("write failed: {e}"))?;
    let mut buf = [0u8; 512];
    let n = stream
        .read(&mut buf)
        .map_err(|e| format!("read failed: {e}"))?;
    let head = String::from_utf8_lossy(&buf[..n]);
    let status = head.lines().next().unwrap_or("(empty response)").to_string();
    Ok(status)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return ExitCode::SUCCESS;
    }

    let mut data_dir: Option<PathBuf> = None;
    let mut init = false;
    let mut dashboard = false;
    let mut check: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                i += 1;
                match args.get(i) {
                    Some(p) => data_dir = Some(PathBuf::from(p)),
                    None => {
                        eprintln!("--data-dir needs a path");
                        return ExitCode::FAILURE;
                    }
                }
            }
            "--init" => init = true,
            "--dashboard" => dashboard = true,
            "--check-host" => {
                i += 1;
                match args.get(i) {
                    Some(u) => check = Some(u.clone()),
                    None => {
                        eprintln!("--check-host needs a URL");
                        return ExitCode::FAILURE;
                    }
                }
            }
            other => {
                eprintln!("unknown argument: {other} (try --help)");
                return ExitCode::FAILURE;
            }
        }
        i += 1;
    }

    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("qumi-desktop"));
    let root = data_dir.unwrap_or_else(|| portable_data_dir(&exe));

    if dashboard {
        println!(
            "Dashboard concept: qq's local server serves /dashboard \
             (sidebar: Connected Devices, Statistics, Web Page, Settings).\n\
             This scaffold does not embed the server yet. Once qq is hosting, \
             open http://127.0.0.1:<port>/dashboard or probe it with \
             --check-host. Data dir would be: {}",
            root.display()
        );
        return ExitCode::SUCCESS;
    }

    if let Some(url) = check {
        return match check_host(&url) {
            Ok(status) => {
                println!("{url}/dashboard -> {status}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("host check failed: {e}");
                ExitCode::FAILURE
            }
        };
    }

    // Default / --init: create the portable layout and say plainly that
    // the GUI is not built yet. Creating folders is real; nothing else
    // is claimed.
    match init_data_dir(&root) {
        Ok(()) => {
            println!("qq.data layout ready at {}", root.display());
            for sub in DATA_SUBDIRS {
                println!("  {}", root.join(sub).display());
            }
            if !init {
                println!(
                    "\nScaffold only: the egui GUI and embedded qq server are not \
                     built yet (see desktop/README.md). Nothing here chats, \
                     trains, or hosts yet."
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("could not create {}: {e}", root.display());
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
        assert_eq!(
            portable_data_dir(exe),
            PathBuf::from("/some/folder/qq.data")
        );
    }

    #[test]
    fn parses_http_urls() {
        assert_eq!(
            parse_http_url("http://127.0.0.1:8080/dashboard").unwrap(),
            ("127.0.0.1".to_string(), 8080, "/dashboard".to_string())
        );
        assert_eq!(
            parse_http_url("http://localhost").unwrap(),
            ("localhost".to_string(), 80, "/".to_string())
        );
        assert!(parse_http_url("https://example.com").is_err());
        assert!(parse_http_url("http://").is_err());
    }

    #[test]
    fn init_creates_layout() {
        let root = env::temp_dir().join(format!("qumi-desktop-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        init_data_dir(&root).unwrap();
        for sub in DATA_SUBDIRS {
            assert!(root.join(sub).is_dir(), "missing {sub}");
        }
        let _ = fs::remove_dir_all(&root);
    }
}

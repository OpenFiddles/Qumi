//! libqq-dashboard binary: `libqq-dashboard [--bind 127.0.0.1] [--port 7878]
//! [--data-dir qq.data] [--share-dir qq.data/share] [--models-dir DIR]
//! [--tools system|termux|bundled]`
//! Token comes from QUMI_DASH_TOKEN (never a CLI arg — args show in `ps`).

use qq_dashboard::{serve, Config, ToolsChoice};
use std::path::PathBuf;

fn main() {
    let mut config = Config::default();
    if let Ok(token) = std::env::var("QUMI_DASH_TOKEN") {
        config.token = token;
    }
    // Secrets/endpoints from env only (never CLI args: ps shows them).
    if let Ok(v) = std::env::var("QUMI_QQ_ENDPOINT") { config.qq_endpoint = v; }
    if let Ok(v) = std::env::var("QUMI_QQ_TOKEN") { config.qq_token = v; }
    if let Ok(v) = std::env::var("QUMI_WEBTEK_URL") { config.webtek_url = v; }
    if let Ok(v) = std::env::var("QUMI_WEBTEK_TOKEN") { config.webtek_token = v; }
    if let Ok(cfg_path) = std::env::var("QUMI_DASH_CONFIG") {
        if let Ok(text) = std::fs::read_to_string(&cfg_path) {
            let file_cfg = Config::from_kv(&text);
            let token = config.token.clone();
            config = file_cfg;
            if !token.is_empty() {
                config.token = token;
            }
        }
    }
    // After the config file, so the environment wins over it here.
    if let Ok(v) = std::env::var("QUMI_MODELS_DIR") {
        if !v.is_empty() {
            config.models_dir = Some(PathBuf::from(v));
        }
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let next = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--bind" => config.bind = next,
            "--port" => config.port = next.parse().unwrap_or(config.port),
            "--data-dir" => config.data_dir = PathBuf::from(next),
            "--share-dir" => config.share_dir = PathBuf::from(next),
            "--models-dir" => config.models_dir = Some(PathBuf::from(next)),
            "--tools" => {
                if let Some(t) = ToolsChoice::parse(&next) {
                    config.tools = t;
                }
            }
            "--qq-endpoint" => config.qq_endpoint = next,
            "--help" | "-h" => {
                println!(
                    "libqq-dashboard — Qumi dashboard service\n\
                     usage: libqq-dashboard [--bind IP] [--port N] [--data-dir DIR] [--qq-endpoint URL]\n\
                     \x20                      [--share-dir DIR] [--models-dir DIR] [--tools system|termux|bundled]\n\
                     token: set QUMI_DASH_TOKEN in the environment.\n\
                     LAN access: --bind 0.0.0.0 (only with a long token; anyone on\n\
                     the network can then reach the login page)."
                );
                return;
            }
            other => eprintln!("ignoring unknown argument: {other}"),
        }
        i += 2;
    }
    if let Err(e) = serve(config) {
        eprintln!("libqq-dashboard failed: {e}");
        std::process::exit(1);
    }
}

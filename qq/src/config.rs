//! User settings in .qumi-config (key=value), one place that knows
//! the keys: CPU threads, server bind/token, alongside-model choice.
//!
//! Keys:
//!   cpu_threads=all|auto|<n>     (default auto = all available cores)
//!   server_bind=local|lan        (default lan, the historical default)
//!   server_token_mode=on|off     (default on for lan, off for local)
//!   server_token=<hex>           (stored only when the user opts in
//!                                 via `qq config token rotate/on`)
//!   model_mode=native|alongside  (Option C: open-weight model beside
//!                                 her native brain, never replacing it)
//!   selected_model=<registry name>
//!
//! Token honesty: a stored token is a shared secret for a trusted
//! LAN over plain HTTP — not account auth, not encryption. `show`
//! prints it only on the user's own explicit command.

use crate::store::Store;

/// Cores this device reports (std::thread::available_parallelism).
pub fn available_cores() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .max(1)
}

/// Resolve the thread setting to a concrete count. "all"/"auto"
/// (and the unset default) use every core the OS reports; a number
/// is clamped to 1..=64 and never exceeds cores by much — asking
/// for more threads than cores just thrashes a phone.
pub fn resolve_threads(store: &Store) -> usize {
    resolve_threads_value(store.config_get("cpu_threads").as_deref())
}

pub fn resolve_threads_value(value: Option<&str>) -> usize {
    let cores = available_cores();
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("all") | Some("auto") => cores,
        Some(v) => v
            .parse::<usize>()
            .map(|n| n.clamp(1, 64).min(cores.max(1) * 2))
            .unwrap_or(cores),
    }
}

pub fn set_threads(store: &Store, value: &str) -> Result<String, String> {
    let v = value.trim().to_ascii_lowercase();
    if v == "all" || v == "auto" {
        store.config_set("cpu_threads", &v).map_err(|e| e.to_string())?;
        return Ok(format!(
            "cpu_threads={v} ({} cores on this device — training chunking uses them all)",
            available_cores()
        ));
    }
    match v.parse::<usize>() {
        Ok(n) if (1..=64).contains(&n) => {
            store.config_set("cpu_threads", &n.to_string()).map_err(|e| e.to_string())?;
            Ok(format!("cpu_threads={n} (device reports {} cores)", available_cores()))
        }
        _ => Err("usage: qq config threads all|auto|<1-64>".into()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bind {
    Local,
    Lan,
}

impl Bind {
    pub fn name(&self) -> &'static str {
        match self {
            Bind::Local => "local",
            Bind::Lan => "lan",
        }
    }
    pub fn addr(&self) -> &'static str {
        match self {
            Bind::Local => "127.0.0.1",
            Bind::Lan => "0.0.0.0",
        }
    }
}

pub fn server_bind(store: &Store) -> Bind {
    match store.config_get("server_bind").as_deref() {
        Some("local") => Bind::Local,
        _ => Bind::Lan,
    }
}

pub fn set_server_bind(store: &Store, value: &str) -> Result<String, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "local" => {
            store.config_set("server_bind", "local").map_err(|e| e.to_string())?;
            Ok("server_bind=local (127.0.0.1 only — this device)".into())
        }
        "lan" => {
            store.config_set("server_bind", "lan").map_err(|e| e.to_string())?;
            Ok("server_bind=lan (0.0.0.0 — other devices on your network; keep the token on)".into())
        }
        _ => Err("usage: qq config server local|lan".into()),
    }
}

/// Token mode: explicit config wins; otherwise on for LAN, off local
/// (the historical behavior, preserved).
pub fn token_enabled(store: &Store, bind: Bind) -> bool {
    match store.config_get("server_token_mode").as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => bind == Bind::Lan,
    }
}

pub fn stored_token(store: &Store) -> Option<String> {
    store
        .config_get("server_token")
        .filter(|t| t.len() >= 8 && t.chars().all(|c| c.is_ascii_hexdigit()))
}

/// `qq config token on|off|rotate|show`.
/// on: enable + ensure a stored token exists (created if missing).
/// rotate: new stored token (old one stops working next serve).
/// show: print the stored token (user's own explicit command only).
/// off: no token gate — on LAN that means anyone on the network.
pub fn token_command(store: &Store, action: &str) -> Result<String, String> {
    match action.trim().to_ascii_lowercase().as_str() {
        "on" => {
            store.config_set("server_token_mode", "on").map_err(|e| e.to_string())?;
            match stored_token(store) {
                Some(_) => Ok("server token: on (stored token kept; `qq config token show` to see it)".into()),
                None => {
                    let token = crate::serve::generate_token();
                    store.config_set("server_token", &token).map_err(|e| e.to_string())?;
                    Ok(format!(
                        "server token: on, new token stored: {token}\n(plain HTTP shared secret for your trusted LAN — not encryption)"
                    ))
                }
            }
        }
        "off" => {
            store.config_set("server_token_mode", "off").map_err(|e| e.to_string())?;
            Ok("server token: off. On LAN anyone on the network can talk to her — local bind is safer without a token.".into())
        }
        "rotate" => {
            let token = crate::serve::generate_token();
            store.config_set("server_token_mode", "on").map_err(|e| e.to_string())?;
            store.config_set("server_token", &token).map_err(|e| e.to_string())?;
            Ok(format!(
                "server token rotated: {token}\n(the old token stops working the next time qq serve starts)"
            ))
        }
        "show" => match stored_token(store) {
            Some(token) => Ok(format!(
                "server token: {token} (mode {})",
                if token_enabled(store, server_bind(store)) { "on" } else { "off" }
            )),
            None => Ok(
                "no stored server token. `qq serve` on LAN generates a fresh one each run; \
                 `qq config token on` stores one so it stays the same."
                    .into(),
            ),
        },
        _ => Err("usage: qq config token on|off|rotate|show".into()),
    }
}

/// The token a serve run should gate with, given bind + overrides.
/// CLI flags beat config; config beats the historical default.
pub fn serve_token(store: &Store, bind: Bind, cli_token: Option<bool>) -> Option<String> {
    let enabled = cli_token.unwrap_or_else(|| token_enabled(store, bind));
    if !enabled {
        return None;
    }
    // Stored token if the user opted into one; otherwise ephemeral
    // per-run (historical LAN behavior).
    Some(stored_token(store).unwrap_or_else(crate::serve::generate_token))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelMode {
    /// Her native learned-association brain only (default).
    Native,
    /// Option C: selected open-weight model alongside her brain.
    /// Its output is labeled as the model's, never passed off as hers.
    Alongside,
}

pub fn model_mode(store: &Store) -> ModelMode {
    match store.config_get("model_mode").as_deref() {
        Some("alongside") => ModelMode::Alongside,
        _ => ModelMode::Native,
    }
}

pub fn selected_model(store: &Store) -> Option<String> {
    store
        .config_get("selected_model")
        .filter(|m| !m.trim().is_empty() && m != "none")
}

pub fn set_model_mode(store: &Store, value: &str) -> Result<String, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "native" => {
            store.config_set("model_mode", "native").map_err(|e| e.to_string())?;
            Ok("model_mode=native (her learned brain only)".into())
        }
        "alongside" => {
            store.config_set("model_mode", "alongside").map_err(|e| e.to_string())?;
            Ok(format!(
                "model_mode=alongside (Option C: {} beside her native brain, output labeled as the model's)",
                selected_model(store).unwrap_or_else(|| "no model selected yet — qq model select <name>".into())
            ))
        }
        _ => Err("usage: qq config model-mode native|alongside".into()),
    }
}

pub fn select_model(store: &Store, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name == "none" || name.is_empty() {
        store.config_set("selected_model", "none").map_err(|e| e.to_string())?;
        return Ok("selected_model=none".into());
    }
    if !crate::model::list_models(store).iter().any(|m| m.name == name) {
        return Err(format!(
            "no model named {name:?} in the registry — `qq model list`, then `qq model pull|add` first"
        ));
    }
    store.config_set("selected_model", name).map_err(|e| e.to_string())?;
    Ok(format!(
        "selected_model={name} (mode: {}; enable alongside with: qq config model-mode alongside)",
        match model_mode(store) {
            ModelMode::Native => "native",
            ModelMode::Alongside => "alongside",
        }
    ))
}

/// Settings summary for `qq config` / GET /api/settings. The token
/// value itself is never included here — only its mode.
pub fn settings_summary(store: &Store) -> String {
    let bind = server_bind(store);
    format!(
        "cpu_threads={} ({} cores, using {})\nserver_bind={} ({})\nserver_token_mode={} (stored token: {})\nmodel_mode={}\nselected_model={}\nqbits_enabled={}\n",
        store.config_get("cpu_threads").unwrap_or_else(|| "auto".into()),
        available_cores(),
        resolve_threads(store),
        bind.name(),
        bind.addr(),
        if token_enabled(store, bind) { "on" } else { "off" },
        if stored_token(store).is_some() { "yes" } else { "no (ephemeral per serve run)" },
        match model_mode(store) {
            ModelMode::Native => "native",
            ModelMode::Alongside => "alongside",
        },
        selected_model(store).unwrap_or_else(|| "none".into()),
        crate::qbits::qbits_enabled(store),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_store(tag: &str) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("qumi-config-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        (store, dir)
    }

    #[test]
    fn threads_all_and_numbers() {
        let (store, dir) = temp_store("threads");
        assert_eq!(resolve_threads(&store), available_cores());
        set_threads(&store, "all").unwrap();
        assert_eq!(resolve_threads(&store), available_cores());
        set_threads(&store, "1").unwrap();
        assert_eq!(resolve_threads(&store), 1);
        assert!(set_threads(&store, "0").is_err());
        assert!(set_threads(&store, "lots").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn server_bind_and_token_lifecycle() {
        let (store, dir) = temp_store("token");
        // Historical defaults: LAN + ephemeral token.
        assert_eq!(server_bind(&store), Bind::Lan);
        assert!(serve_token(&store, Bind::Lan, None).is_some());
        assert!(serve_token(&store, Bind::Local, None).is_none());
        // Local bind via config.
        set_server_bind(&store, "local").unwrap();
        assert_eq!(server_bind(&store), Bind::Local);
        // Token on stores one; serve reuses it; rotate changes it.
        let msg = token_command(&store, "on").unwrap();
        assert!(msg.contains("token"), "{msg}");
        let first = stored_token(&store).unwrap();
        assert_eq!(serve_token(&store, Bind::Local, None).as_deref(), Some(first.as_str()));
        token_command(&store, "rotate").unwrap();
        let second = stored_token(&store).unwrap();
        assert_ne!(first, second);
        assert!(token_command(&store, "show").unwrap().contains(&second));
        // Off wins even on LAN; CLI override beats config.
        token_command(&store, "off").unwrap();
        assert!(serve_token(&store, Bind::Lan, None).is_none());
        assert!(serve_token(&store, Bind::Lan, Some(true)).is_some());
        assert!(settings_summary(&store).contains("server_token_mode=off"));
        assert!(!settings_summary(&store).contains(&second), "summary must not leak token");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn model_selection_requires_registry_entry() {
        let (store, dir) = temp_store("model");
        assert_eq!(model_mode(&store), ModelMode::Native);
        assert!(select_model(&store, "ghost").is_err());
        crate::agent::ensure_agent_layout(&store).unwrap();
        let gguf = dir.join("tiny.gguf");
        std::fs::write(&gguf, crate::model::synthetic_gguf()).unwrap();
        crate::model::add_local_model(&store, &gguf, false).unwrap();
        select_model(&store, "tiny").unwrap();
        set_model_mode(&store, "alongside").unwrap();
        assert_eq!(model_mode(&store), ModelMode::Alongside);
        assert_eq!(selected_model(&store).as_deref(), Some("tiny"));
        select_model(&store, "none").unwrap();
        assert!(selected_model(&store).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Assistant tool-actions registry — what Qumi can DO, honestly.
//!
//! Each tool names the permission it needs and whether qq core can
//! actually perform it. Safe local actions run for real. Sensitive
//! platform actions (SMS, calls, health, screen, Termux, install)
//! are catalogued as unavailable-in-core: they belong to the OS app
//! layer with the user's granted permission, and qq NEVER bypasses
//! an OS denial. Write/train/scrape tools need explicit per-run
//! consent; any tool can be switched off in config
//! (`tool_<name>=off`).

use crate::brain::Brain;
use crate::store::Store;

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub permission: &'static str,
    /// read | write | sensitive
    pub risk: &'static str,
    pub needs_consent: bool,
    pub available: bool,
    pub note: &'static str,
}

pub fn catalog() -> Vec<ToolSpec> {
    let t = |name, description, permission, risk, needs_consent, available, note| ToolSpec {
        name, description, permission, risk, needs_consent, available, note,
    };
    vec![
        t("stats", "her chunks/associations/mood", "none", "read", false, true, ""),
        t("diary", "read her diary entries", "none", "read", false, true, ""),
        t("dreams", "list her dream log", "none", "read", false, true, ""),
        t("math", "solve arithmetic by thought with self-check", "none", "read", false, true, ""),
        t("say", "talk to her (she learns from it)", "none", "write", false, true, ""),
        t("media_image", "make a PNG from her chunk walk", "storage", "write", true, true,
          "chunk-walk render, not diffusion"),
        t("media_audio", "make a WAV from her chunk walk", "storage", "write", true, true,
          "chunk-walk notes, not a voice model"),
        t("media_video", "make a GIF from her chunk walk", "storage", "write", true, true,
          "chunk-walk frames, not a video model"),
        t("train_text", "learn from text you give her", "none", "write", true, true, ""),
        t("scrape_url", "fetch a page (robots honored) and learn", "internet", "write", true, true,
          "consent per exact URL; robots/ToS respected"),
        t("model_list", "list registered open-weight models", "none", "read", false, true, ""),
        t("model_generate", "generate with the selected alongside model", "none", "read", false, true,
          "output labeled as the model's, never hers"),
        t("files_list", "list files in her qq.agent home", "storage", "read", false, true,
          "her own directory only, no traversal"),
        t("work_enqueue", "queue a job for a connected device", "network", "write", true, true,
          "allowlisted job kinds only"),
        // Platform actions: catalogued, never bypassed.
        t("sms_send", "send a text message", "sms", "sensitive", true, false,
          "OS app layer only, with granted SMS permission; qq core cannot and will not bypass"),
        t("call_log", "read call history", "call_log", "sensitive", true, false,
          "OS app layer only, off by default"),
        t("health", "read health/body sensors", "health", "sensitive", true, false,
          "age-gated 18+ design, off by default; not for minors"),
        t("screen_view", "see screen content", "screen", "sensitive", true, false,
          "only via OS consent (MediaProjection/portal), never silent"),
        t("termux_command", "run a Termux command", "termux", "sensitive", true, false,
          "only if Termux installed and user enables it; no shell from qq core"),
        t("install_app", "install an app", "install_unknown", "sensitive", true, false,
          "Android confirmation UI only; she never installs silently"),
        t("location", "read device location", "location", "sensitive", true, false,
          "OS app layer only, off by default"),
        t("notifications", "post a notification / nudge", "notifications", "write", true, false,
          "OS app layer; nudges are her decision, delivery is the OS's"),
    ]
}

pub fn spec(name: &str) -> Option<ToolSpec> {
    catalog().into_iter().find(|t| t.name == name)
}

fn tool_disabled(store: &Store, name: &str) -> bool {
    store.config_get(&format!("tool_{name}")).as_deref() == Some("off")
}

/// Run a tool. `arg` is the tool's text input (prompt/url/path).
/// Consent must be explicit for consent tools; unavailable tools
/// refuse with the reason. Nothing here shells out or bypasses OS
/// permissions.
pub fn run_tool(
    store: &Store,
    brain: &mut Brain,
    name: &str,
    arg: &str,
    consent: bool,
) -> Result<String, String> {
    let spec = spec(name).ok_or_else(|| format!(
        "unknown tool {name:?} (qq tools list)"))?;
    if !spec.available {
        return Err(format!(
            "tool {} unavailable in qq core: {} (permission: {})",
            spec.name, spec.note, spec.permission));
    }
    if tool_disabled(store, name) {
        return Err(format!("tool {name} is switched off in config (tool_{name}=off)"));
    }
    if spec.needs_consent && !consent {
        return Err(format!(
            "tool {name} needs explicit consent for this run (--consent)"));
    }
    match name {
        "stats" => Ok(format!(
            "chunks={} associations={} exchanges={} mood={:.2} curiosity={:.2} dreams={}",
            brain.nodes.len(), brain.association_count(), brain.exchanges,
            brain.mood, brain.curiosity, brain.dream_log.len())),
        "diary" => Ok(crate::diary::read_diary(store, 20)),
        "dreams" => {
            if brain.dream_log.is_empty() {
                Ok("no dreams logged yet".into())
            } else {
                Ok(brain.dream_log.iter().rev().take(20)
                    .map(|d| d.join(" "))
                    .collect::<Vec<_>>().join("\n"))
            }
        }
        "math" => crate::think::solve_math(arg)
            .map(|s| format!("{}\n{}", s.think_block(), s.answer))
            .ok_or_else(|| "not an arithmetic prompt".to_string()),
        "say" => Ok(brain.respond_to_text_events(arg, "tool", |_| {}).join(" ")),
        "media_image" | "media_audio" | "media_video" => {
            let (kind, ext) = match name {
                "media_image" => ("image", "png"),
                "media_audio" => ("audio", "wav"),
                _ => ("video", "gif"),
            };
            let dest = crate::agent::agent_dir(store).join("media")
                .join(format!("tool-{kind}-{}.{ext}", crate::life::now_unix()));
            let (bytes, walk) = match name {
                "media_image" => crate::media::create_image(brain, arg, &dest)?,
                "media_audio" => crate::media::create_audio(brain, arg, &dest)?,
                _ => crate::media::create_video(brain, arg, &dest)?,
            };
            Ok(format!("wrote {} ({bytes} bytes) from chunks {} · {}",
                dest.display(), walk.join(" "), crate::media::HOOK_NOTE))
        }
        "train_text" => {
            let report = crate::scrape::learn_from_text(brain, arg, "tool:train_text");
            Ok(format!("kept {} of {} sentences, learned {} chunks",
                report.sentences_kept, report.sentences_seen, report.chunks_learned))
        }
        "scrape_url" => {
            let url = arg.trim();
            let bytes = crate::scrape::fetch(url)?;
            let text = crate::scrape::html_to_text(&String::from_utf8_lossy(&bytes));
            let report = crate::scrape::learn_from_text(brain, &text, url);
            Ok(format!("scraped {url}: kept {} sentences, learned {} chunks",
                report.sentences_kept, report.chunks_learned))
        }
        "model_list" => {
            let models = crate::model::list_models(store);
            if models.is_empty() {
                Ok("no models registered (qq model pull/add)".into())
            } else {
                Ok(models.iter().map(|m| format!(
                    "{} · {} · {} bytes{} · license {}",
                    m.name, m.source, m.bytes,
                    if m.compressed { " · chunk-compressed" } else { "" },
                    if m.license.is_empty() { "unknown/local" } else { &m.license }))
                    .collect::<Vec<_>>().join("\n"))
            }
        }
        "model_generate" => {
            let (model, text) = crate::model::alongside_generate(store, arg, 32)?;
            Ok(format!("[alongside model {model}, not Qumi] {text}"))
        }
        "files_list" => {
            // Her qq.agent home only; arg is a subdir name, sanitized
            // to a single component — no traversal out.
            let sub = crate::agent::sanitize_name(arg.trim());
            let dir = if arg.trim().is_empty() {
                crate::agent::agent_dir(store)
            } else {
                crate::agent::agent_dir(store).join(&sub)
            };
            if !dir.exists() {
                return Ok(format!("{}: (no such folder in her home)", dir.display()));
            }
            let mut names: Vec<String> = std::fs::read_dir(&dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            names.sort();
            Ok(format!("{}: {}", dir.display(),
                if names.is_empty() { "(empty)".into() } else { names.join(", ") }))
        }
        "work_enqueue" => {
            // arg: "<kind> <payload...>"
            let (kind, payload) = arg.split_once(' ')
                .ok_or("usage: work_enqueue <kind> <payload>")?;
            let job = crate::work::enqueue_job(store, kind, payload, consent)?;
            Ok(format!("queued job {} ({}) for a connected device", job.id, job.kind))
        }
        _ => Err(format!("tool {name} catalogued but not wired")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_gates_consent_availability_and_off_switch() {
        let dir = std::env::temp_dir().join(format!("qumi-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        crate::agent::ensure_agent_layout(&store).unwrap();
        let mut brain = store.load().unwrap();

        assert!(catalog().len() >= 20);
        assert!(run_tool(&store, &mut brain, "math", "what is 2 + 3?", false)
            .unwrap().contains("2 + 3 = 5"));
        // Consent gate.
        assert!(run_tool(&store, &mut brain, "train_text",
            "the cat sleeps warm today.", false).unwrap_err().contains("consent"));
        assert!(run_tool(&store, &mut brain, "train_text",
            "the cat sleeps warm today.", true).unwrap().contains("learned"));
        // Sensitive platform tools refuse, never bypass.
        for name in ["sms_send", "health", "screen_view", "termux_command"] {
            let err = run_tool(&store, &mut brain, name, "x", true).unwrap_err();
            assert!(err.contains("unavailable in qq core"), "{name}: {err}");
        }
        // Off switch.
        store.config_set("tool_math", "off").unwrap();
        assert!(run_tool(&store, &mut brain, "math", "2 + 3", false)
            .unwrap_err().contains("switched off"));
        // files_list cannot traverse out of her home.
        let out = run_tool(&store, &mut brain, "files_list", "../../etc", false).unwrap();
        assert!(out.contains("qq.agent/etc"), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

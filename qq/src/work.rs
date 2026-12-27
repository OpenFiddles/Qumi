//! Workload sharing between connected devices — real queue.
//!
//! Devices register, jobs are enqueued (allowlisted kinds only,
//! never arbitrary shell), a device claims the oldest queued job
//! under a lease, and posts its result back. State is plain files
//! under qq.agent/work/ so it survives restarts and can be inspected
//! by hand. Sync proposals carry a .neurons payload plus a diff
//! preview and stay PENDING until a human approves — ask-first,
//! never silent merge (merge itself is neurons::sync_import).

use crate::agent::{agent_dir, sanitize_name};
use crate::brain::Brain;
use crate::store::Store;
use std::path::{Path, PathBuf};

pub const JOB_KINDS: &[&str] = &[
    "train_text",
    "think_math",
    "say",
    "stats",
    "media_image",
    "media_audio",
    "media_video",
    "scrape_train",
];
pub const MAX_PAYLOAD_BYTES: usize = 256 * 1024;
pub const LEASE_SECS: u64 = 300;

pub fn work_dir(store: &Store) -> PathBuf {
    agent_dir(store).join("work")
}
fn devices_dir(store: &Store) -> PathBuf { work_dir(store).join("devices") }
fn jobs_dir(store: &Store) -> PathBuf { work_dir(store).join("jobs") }
fn proposals_dir(store: &Store) -> PathBuf { work_dir(store).join("proposals") }

fn write_meta(dir: &Path, pairs: &[(&str, &str)]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut text = String::new();
    for (k, v) in pairs {
        // Meta values are single-line; payloads live in own files.
        text.push_str(&format!("{k}={}\n", v.replace('\n', " ")));
    }
    std::fs::write(dir.join("meta.txt"), text).map_err(|e| e.to_string())
}
fn read_meta(dir: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(dir.join("meta.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}
fn meta_get(meta: &[(String, String)], key: &str) -> String {
    meta.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default()
}
fn sorted_subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    out.sort();
    out
}
fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}-{}", crate::life::now_unix(),
        &crate::agent::new_uuid()[..8])
}

// ---- devices ----

#[derive(Debug, Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub last_seen: u64,
}

pub fn register_device(store: &Store, name: &str, kind: &str) -> Result<Device, String> {
    let id = sanitize_name(name);
    if id.is_empty() || id == "unnamed" && name.trim().is_empty() {
        return Err("device name required".into());
    }
    let now = crate::life::now_unix();
    write_meta(&devices_dir(store).join(&id), &[
        ("id", &id), ("name", name.trim()), ("kind", kind.trim()),
        ("last_seen", &now.to_string()),
    ])?;
    Ok(Device { id, name: name.trim().into(), kind: kind.trim().into(), last_seen: now })
}

pub fn list_devices(store: &Store) -> Vec<Device> {
    sorted_subdirs(&devices_dir(store)).iter().map(|dir| {
        let meta = read_meta(dir);
        Device {
            id: meta_get(&meta, "id"),
            name: meta_get(&meta, "name"),
            kind: meta_get(&meta, "kind"),
            last_seen: meta_get(&meta, "last_seen").parse().unwrap_or(0),
        }
    }).collect()
}

// ---- jobs ----

#[derive(Debug, Clone)]
pub struct Job {
    pub id: String,
    pub kind: String,
    pub status: String, // queued | claimed | done | failed
    pub created: u64,
    pub claimed_by: String,
    pub lease_until: u64,
    pub consent: bool,
    pub payload: String,
    pub result: String,
}

fn load_job(dir: &Path) -> Job {
    let meta = read_meta(dir);
    Job {
        id: meta_get(&meta, "id"),
        kind: meta_get(&meta, "kind"),
        status: meta_get(&meta, "status"),
        created: meta_get(&meta, "created").parse().unwrap_or(0),
        claimed_by: meta_get(&meta, "claimed_by"),
        lease_until: meta_get(&meta, "lease_until").parse().unwrap_or(0),
        consent: meta_get(&meta, "consent") == "true",
        payload: std::fs::read_to_string(dir.join("payload.txt")).unwrap_or_default(),
        result: std::fs::read_to_string(dir.join("result.txt")).unwrap_or_default(),
    }
}
fn save_job_meta(store: &Store, job: &Job) -> Result<(), String> {
    write_meta(&jobs_dir(store).join(&job.id), &[
        ("id", &job.id), ("kind", &job.kind), ("status", &job.status),
        ("created", &job.created.to_string()),
        ("claimed_by", &job.claimed_by),
        ("lease_until", &job.lease_until.to_string()),
        ("consent", if job.consent { "true" } else { "false" }),
    ])
}

pub fn enqueue_job(store: &Store, kind: &str, payload: &str, consent: bool)
    -> Result<Job, String> {
    if !JOB_KINDS.contains(&kind) {
        return Err(format!(
            "job kind {kind:?} not allowed (allowlist: {}) — no arbitrary commands",
            JOB_KINDS.join(", ")));
    }
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(format!("payload over {MAX_PAYLOAD_BYTES} bytes"));
    }
    if kind == "scrape_train" && !consent {
        return Err("scrape_train needs explicit consent for that exact URL".into());
    }
    let job = Job {
        id: new_id("job"),
        kind: kind.into(),
        status: "queued".into(),
        created: crate::life::now_unix(),
        claimed_by: String::new(),
        lease_until: 0,
        consent,
        payload: payload.to_string(),
        result: String::new(),
    };
    let dir = jobs_dir(store).join(&job.id);
    save_job_meta(store, &job)?;
    std::fs::write(dir.join("payload.txt"), payload).map_err(|e| e.to_string())?;
    Ok(job)
}

pub fn list_jobs(store: &Store) -> Vec<Job> {
    let mut jobs: Vec<Job> = sorted_subdirs(&jobs_dir(store))
        .iter().map(|d| load_job(d)).collect();
    jobs.sort_by_key(|j| j.created);
    jobs
}

pub fn get_job(store: &Store, id: &str) -> Option<Job> {
    let id = sanitize_name(id);
    let dir = jobs_dir(store).join(&id);
    if dir.exists() { Some(load_job(&dir)) } else { None }
}

/// Claim the oldest queued job (or one whose lease expired).
/// The claiming device must be registered first.
pub fn claim_job(store: &Store, device_id: &str) -> Result<Option<Job>, String> {
    let device_id = sanitize_name(device_id);
    if !devices_dir(store).join(&device_id).exists() {
        return Err(format!("device {device_id:?} not registered (POST /api/devices/register)"));
    }
    // Touch last_seen.
    if let Some(dev) = list_devices(store).into_iter().find(|d| d.id == device_id) {
        let _ = register_device(store, &dev.name, &dev.kind);
    }
    let now = crate::life::now_unix();
    for mut job in list_jobs(store) {
        if job.status == "queued"
            || (job.status == "claimed" && job.lease_until < now) {
            job.status = "claimed".into();
            job.claimed_by = device_id.clone();
            job.lease_until = now + LEASE_SECS;
            save_job_meta(store, &job)?;
            return Ok(Some(job));
        }
    }
    Ok(None)
}

pub fn complete_job(store: &Store, id: &str, device_id: &str, result: &str, ok: bool)
    -> Result<Job, String> {
    let mut job = get_job(store, id).ok_or_else(|| format!("no job {id}"))?;
    if job.status != "claimed" {
        return Err(format!("job {} is {}, not claimed", job.id, job.status));
    }
    if job.claimed_by != sanitize_name(device_id) {
        return Err(format!("job {} claimed by {}, not {device_id}",
            job.id, job.claimed_by));
    }
    if result.len() > MAX_PAYLOAD_BYTES {
        return Err("result too large".into());
    }
    job.status = if ok { "done".into() } else { "failed".into() };
    let dir = jobs_dir(store).join(&job.id);
    std::fs::write(dir.join("result.txt"), result).map_err(|e| e.to_string())?;
    job.result = result.to_string();
    save_job_meta(store, &job)?;
    Ok(job)
}

/// Execute a claimed job on THIS device (the host doing its share).
/// Same allowlist; scrape still needs the job's consent flag and
/// robots rules inside scrape::fetch.
pub fn execute_job(store: &Store, brain: &mut Brain, job: &Job) -> Result<String, String> {
    match job.kind.as_str() {
        "train_text" => {
            let report = crate::scrape::learn_from_text(brain, &job.payload, "work:train_text");
            Ok(format!("kept {} of {} sentences, learned {} chunks",
                report.sentences_kept, report.sentences_seen, report.chunks_learned))
        }
        "think_math" => crate::think::solve_math(&job.payload)
            .map(|s| format!("{}\n{}", s.think_block(), s.answer))
            .ok_or_else(|| "not an arithmetic prompt".to_string()),
        "say" => {
            let reply = brain.respond_to_text_events(&job.payload, "work", |_| {});
            Ok(reply.join(" "))
        }
        "stats" => Ok(format!(
            "chunks={} associations={} exchanges={} mood={:.2} curiosity={:.2}",
            brain.nodes.len(), brain.association_count(), brain.exchanges,
            brain.mood, brain.curiosity)),
        "media_image" | "media_audio" | "media_video" => {
            let ext = match job.kind.as_str() {
                "media_image" => "png",
                "media_audio" => "wav",
                _ => "gif",
            };
            let dest = work_dir(store).join("results").join(format!("{}.{ext}", job.id));
            let (bytes, walk) = match job.kind.as_str() {
                "media_image" => crate::media::create_image(brain, &job.payload, &dest)?,
                "media_audio" => crate::media::create_audio(brain, &job.payload, &dest)?,
                _ => crate::media::create_video(brain, &job.payload, &dest)?,
            };
            Ok(format!("wrote {} ({bytes} bytes) from chunks {}",
                dest.display(), walk.join(" ")))
        }
        "scrape_train" => {
            if !job.consent {
                return Err("scrape_train job without consent — refused".into());
            }
            let url = job.payload.trim();
            let bytes = crate::scrape::fetch(url)?;
            let text = crate::scrape::html_to_text(&String::from_utf8_lossy(&bytes));
            let report = crate::scrape::learn_from_text(brain, &text, url);
            Ok(format!("scraped {url}: kept {} sentences, learned {} chunks",
                report.sentences_kept, report.chunks_learned))
        }
        other => Err(format!("job kind {other:?} not executable")),
    }
}

// ---- sync proposals (ask-first .neurons merge) ----

#[derive(Debug, Clone)]
pub struct SyncProposal {
    pub id: String,
    pub device: String,
    pub status: String, // pending | approved | rejected
    pub created: u64,
    pub diff: String,
}

/// Store an incoming .neurons as a PENDING proposal with a diff
/// preview. Nothing merges until approve_sync is called.
pub fn propose_sync(store: &Store, device: &str, neurons_bytes: &[u8])
    -> Result<SyncProposal, String> {
    if neurons_bytes.len() > 64 * 1024 * 1024 {
        return Err("sync payload over 64 MiB".into());
    }
    let id = new_id("sync");
    let dir = proposals_dir(store).join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("incoming.neurons");
    std::fs::write(&file, neurons_bytes).map_err(|e| e.to_string())?;
    // Preview verifies checksums + reports conflict/diff, read-only.
    let diff = match crate::neurons::preview(store, &file) {
        Ok(diff) => diff,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!("invalid .neurons proposal: {e}"));
        }
    };
    let proposal = SyncProposal {
        id: id.clone(),
        device: device.trim().to_string(),
        status: "pending".into(),
        created: crate::life::now_unix(),
        diff,
    };
    save_proposal(store, &proposal)?;
    Ok(proposal)
}

fn save_proposal(store: &Store, p: &SyncProposal) -> Result<(), String> {
    let dir = proposals_dir(store).join(&p.id);
    write_meta(&dir, &[
        ("id", &p.id), ("device", &p.device), ("status", &p.status),
        ("created", &p.created.to_string()),
    ])?;
    std::fs::write(dir.join("diff.txt"), &p.diff).map_err(|e| e.to_string())
}

pub fn list_proposals(store: &Store) -> Vec<SyncProposal> {
    sorted_subdirs(&proposals_dir(store)).iter().map(|dir| {
        let meta = read_meta(dir);
        SyncProposal {
            id: meta_get(&meta, "id"),
            device: meta_get(&meta, "device"),
            status: meta_get(&meta, "status"),
            created: meta_get(&meta, "created").parse().unwrap_or(0),
            diff: std::fs::read_to_string(dir.join("diff.txt")).unwrap_or_default(),
        }
    }).collect()
}

fn get_proposal(store: &Store, id: &str) -> Option<SyncProposal> {
    list_proposals(store).into_iter().find(|p| p.id == sanitize_name(id))
}

/// Human approval: merge (association union, backup first) via
/// neurons::sync_import. This is the ONLY path that merges.
pub fn approve_sync(store: &Store, id: &str) -> Result<String, String> {
    let mut proposal = get_proposal(store, id)
        .ok_or_else(|| format!("no sync proposal {id}"))?;
    if proposal.status != "pending" {
        return Err(format!("proposal {} already {}", proposal.id, proposal.status));
    }
    let file = proposals_dir(store).join(&proposal.id).join("incoming.neurons");
    let report = crate::neurons::sync_import(
        store, &file, crate::neurons::SyncMode::Merge)
        .map_err(|e| e.to_string())?;
    proposal.status = "approved".into();
    save_proposal(store, &proposal)?;
    Ok(format!(
        "merged proposal {} from {}: +{} associations, +{} episodes{}",
        proposal.id, proposal.device, report.merged_associations,
        report.merged_episodes,
        report.conflict_warning.map(|w| format!(" (heads-up: {w})")).unwrap_or_default()))
}

pub fn reject_sync(store: &Store, id: &str) -> Result<String, String> {
    let mut proposal = get_proposal(store, id)
        .ok_or_else(|| format!("no sync proposal {id}"))?;
    if proposal.status != "pending" {
        return Err(format!("proposal {} already {}", proposal.id, proposal.status));
    }
    proposal.status = "rejected".into();
    save_proposal(store, &proposal)?;
    Ok(format!("rejected proposal {} — nothing merged", proposal.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(tag: &str) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("qumi-work-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        crate::agent::ensure_agent_layout(&store).unwrap();
        (store, dir)
    }

    #[test]
    fn device_job_claim_result_flow() {
        let (store, dir) = temp_store("flow");
        assert!(claim_job(&store, "ghost").is_err());
        register_device(&store, "phone", "android").unwrap();
        register_device(&store, "pc", "linux").unwrap();
        assert_eq!(list_devices(&store).len(), 2);
        assert!(enqueue_job(&store, "shell", "rm -rf /", false).is_err());
        assert!(enqueue_job(&store, "scrape_train", "https://x/", false).is_err());
        let job = enqueue_job(&store, "think_math", "what is 6 * 7?", false).unwrap();
        let claimed = claim_job(&store, "pc").unwrap().unwrap();
        assert_eq!(claimed.id, job.id);
        assert!(claim_job(&store, "phone").unwrap().is_none());
        // Wrong device cannot complete it.
        assert!(complete_job(&store, &job.id, "phone", "42", true).is_err());
        let mut brain = store.load().unwrap();
        let result = execute_job(&store, &mut brain, &claimed).unwrap();
        assert!(result.contains("42"), "{result}");
        let done = complete_job(&store, &job.id, "pc", &result, true).unwrap();
        assert_eq!(done.status, "done");
        assert_eq!(get_job(&store, &job.id).unwrap().status, "done");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_proposal_ask_first_then_merge() {
        let (store, dir) = temp_store("sync");
        // Export her current brain as the incoming proposal.
        let export = dir.join("incoming.neurons");
        crate::neurons::export(&store, &export, true).unwrap();
        let bytes = std::fs::read(&export).unwrap();
        let proposal = propose_sync(&store, "phone", &bytes).unwrap();
        assert_eq!(proposal.status, "pending");
        assert!(proposal.diff.contains("preview only"), "{}", proposal.diff);
        assert_eq!(list_proposals(&store).len(), 1);
        // Garbage proposals refused and not stored.
        assert!(propose_sync(&store, "phone", b"junk").is_err());
        assert_eq!(list_proposals(&store).len(), 1);
        let merged = approve_sync(&store, &proposal.id).unwrap();
        assert!(merged.contains("merged proposal"), "{merged}");
        assert!(approve_sync(&store, &proposal.id).is_err());
        let p2 = propose_sync(&store, "phone", &bytes).unwrap();
        assert!(reject_sync(&store, &p2.id).unwrap().contains("nothing merged"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Device command queue + workload-sharing job queue.
//!
//! Devices register (presence), then poll to *claim* work addressed to
//! them and *ack* with a result. Nothing is pushed into a device and no
//! command runs anywhere by dashboard fiat: a device only ever receives
//! work it asked for, of an allowlisted kind, and the dashboard records
//! the ack the device chose to send. That is the consent shape.
//!
//! Command kinds (device control): ping, notify, open_url, sync_files,
//! stream_request. Payloads are data for the device app, never shell.
//! Job kinds (workload sharing): train_text, hash_text, echo. A claimed
//! train_text job is text a helper device may train on / relay to its
//! own qq; hash_text is verifiable busywork for proving the queue.
//!
//! State persists to `<data_dir>/queues.tsv` (tab-separated, escaped) so
//! a dashboard restart does not lose queued work.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const COMMAND_KINDS: [&str; 5] = ["ping", "notify", "open_url", "sync_files", "stream_request"];
pub const JOB_KINDS: [&str; 3] = ["train_text", "hash_text", "echo"];
pub const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: u64,
    pub queue: String, // "command" | "job"
    pub target: String, // device name for commands; "" = any device (jobs)
    pub kind: String,
    pub payload: String,
    pub status: String, // queued | claimed | done | failed
    pub claimed_by: String,
    pub result: String,
    pub created_unix: u64,
    pub updated_unix: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}
fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub struct Queues {
    items: Mutex<Vec<Item>>,
    next_id: Mutex<u64>,
    file: PathBuf,
}

impl Queues {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("queues.tsv");
        let mut items = Vec::new();
        let mut max_id = 0u64;
        if let Ok(text) = fs::read_to_string(&file) {
            for line in text.lines() {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() != 10 { continue; }
                let Ok(id) = f[0].parse::<u64>() else { continue };
                max_id = max_id.max(id);
                // Claimed-but-never-acked work returns to the queue on
                // restart: the claimer may be gone, work must not vanish.
                let status = if f[5] == "claimed" { "queued".to_string() } else { unesc(f[5]) };
                items.push(Item {
                    id,
                    queue: unesc(f[1]),
                    target: unesc(f[2]),
                    kind: unesc(f[3]),
                    payload: unesc(f[4]),
                    status,
                    claimed_by: unesc(f[6]),
                    result: unesc(f[7]),
                    created_unix: f[8].parse().unwrap_or(0),
                    updated_unix: f[9].parse().unwrap_or(0),
                });
            }
        }
        Self { items: Mutex::new(items), next_id: Mutex::new(max_id + 1), file }
    }

    fn persist(&self, items: &[Item]) {
        if let Some(parent) = self.file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut text = String::new();
        for i in items {
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                i.id, esc(&i.queue), esc(&i.target), esc(&i.kind), esc(&i.payload),
                esc(&i.status), esc(&i.claimed_by), esc(&i.result),
                i.created_unix, i.updated_unix
            ));
        }
        let tmp = self.file.with_extension("tsv.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &self.file);
        }
    }

    pub fn enqueue(&self, queue: &str, target: &str, kind: &str, payload: &str) -> Result<Item, String> {
        let kinds: &[&str] = match queue {
            "command" => &COMMAND_KINDS,
            "job" => &JOB_KINDS,
            _ => return Err("unknown queue".into()),
        };
        if !kinds.contains(&kind) {
            return Err(format!("kind must be one of {}", kinds.join(", ")));
        }
        if queue == "command" && target.trim().is_empty() {
            return Err("commands need a target device".into());
        }
        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err("payload too large (1 MiB max)".into());
        }
        if kind == "open_url"
            && !(payload.starts_with("http://") || payload.starts_with("https://"))
        {
            return Err("open_url payload must be an http(s) URL".into());
        }
        let mut items = self.items.lock().unwrap();
        let mut next = self.next_id.lock().unwrap();
        let item = Item {
            id: *next,
            queue: queue.into(),
            target: target.into(),
            kind: kind.into(),
            payload: payload.into(),
            status: "queued".into(),
            claimed_by: String::new(),
            result: String::new(),
            created_unix: now(),
            updated_unix: now(),
        };
        *next += 1;
        items.push(item.clone());
        self.persist(&items);
        Ok(item)
    }

    /// Atomically claim the oldest queued item this device may take:
    /// commands only for their target, jobs for any device (or their
    /// named target when set).
    pub fn claim(&self, queue: &str, device: &str) -> Option<Item> {
        if device.trim().is_empty() {
            return None;
        }
        let mut items = self.items.lock().unwrap();
        let idx = items.iter().position(|i| {
            i.queue == queue
                && i.status == "queued"
                && (i.target.is_empty() || i.target == device)
        })?;
        items[idx].status = "claimed".into();
        items[idx].claimed_by = device.into();
        items[idx].updated_unix = now();
        let item = items[idx].clone();
        self.persist(&items);
        Some(item)
    }

    pub fn ack(&self, queue: &str, id: u64, device: &str, ok: bool, result: &str) -> Result<Item, String> {
        if result.len() > MAX_PAYLOAD_BYTES {
            return Err("result too large (1 MiB max)".into());
        }
        let mut items = self.items.lock().unwrap();
        let item = items
            .iter_mut()
            .find(|i| i.queue == queue && i.id == id)
            .ok_or("no such item")?;
        if item.status != "claimed" {
            return Err(format!("item is {}, not claimed", item.status));
        }
        if item.claimed_by != device {
            return Err("only the claiming device may ack".into());
        }
        item.status = if ok { "done".into() } else { "failed".into() };
        item.result = result.into();
        item.updated_unix = now();
        let out = item.clone();
        self.persist(&items);
        Ok(out)
    }

    pub fn list(&self, queue: &str) -> Vec<Item> {
        self.items.lock().unwrap().iter().filter(|i| i.queue == queue).cloned().collect()
    }

    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let items = self.items.lock().unwrap();
        let count = |q: &str, s: &str| items.iter().filter(|i| i.queue == q && i.status == s).count();
        (
            count("command", "queued") + count("command", "claimed"),
            count("command", "done"),
            count("job", "queued") + count("job", "claimed"),
            count("job", "done"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = crate::tests::test_tmp_root().join(format!("qq-queues-test-{}-{}", std::process::id(), now()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn claim_ack_lifecycle_and_targeting() {
        let dir = tmp();
        let q = Queues::load(&dir);
        let c = q.enqueue("command", "phone", "notify", "hi").unwrap();
        q.enqueue("command", "tv", "ping", "").unwrap();
        // TV cannot claim the phone's command; it gets its own.
        let claimed = q.claim("command", "tv").unwrap();
        assert_eq!(claimed.kind, "ping");
        let claimed = q.claim("command", "phone").unwrap();
        assert_eq!(claimed.id, c.id);
        assert!(q.claim("command", "phone").is_none());
        // Only claimer acks.
        assert!(q.ack("command", c.id, "tv", true, "x").is_err());
        let done = q.ack("command", c.id, "phone", true, "shown").unwrap();
        assert_eq!(done.status, "done");
        assert!(q.enqueue("command", "phone", "rm_rf", "/").is_err());
        assert!(q.enqueue("command", "phone", "open_url", "file:///etc/passwd").is_err());
    }

    #[test]
    fn jobs_any_device_and_persistence() {
        let dir = tmp();
        {
            let q = Queues::load(&dir);
            q.enqueue("job", "", "hash_text", "abc").unwrap();
            let j = q.claim("job", "laptop").unwrap();
            assert_eq!(j.kind, "hash_text");
            // leave claimed; restart must requeue, not lose it
        }
        let q = Queues::load(&dir);
        let j = q.claim("job", "desktop").unwrap();
        q.ack("job", j.id, "desktop", true, "ba7816bf").unwrap();
        let q2 = Queues::load(&dir);
        assert_eq!(q2.list("job")[0].status, "done");
        assert_eq!(q2.list("job")[0].result, "ba7816bf");
    }
}

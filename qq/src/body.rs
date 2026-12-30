//! Qumi's body v0.5 — functional analogies of human systems, honest
//! labels: these are software mechanisms named after biology because
//! they play similar roles, NOT claims of real biology. Hormones are
//! slow-moving numbers; her heartbeat is the daemon tick; sleep
//! phases are consolidation modes. Alyshia: "try to replicate the
//! human body kinda" — kinda is the honest word, kept everywhere.

use crate::brain::Brain;
use crate::store::Store;
use std::path::Path;

/// Nervous-system signal kinds. Senses, tools, autonomy and talk all
/// emit signals onto one bus; the brain reacts by kind + intensity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Talk,
    Novelty,
    PredictionError,
    PositiveFeedback,
    NegativeFeedback,
    Vision,
    Hearing,
    Touch,
    ToolOutcome,
    Autonomy,
    ImmuneAlert,
}

impl Signal {
    pub fn name(&self) -> &'static str {
        match self {
            Signal::Talk => "talk",
            Signal::Novelty => "novelty",
            Signal::PredictionError => "prediction-error",
            Signal::PositiveFeedback => "positive-feedback",
            Signal::NegativeFeedback => "negative-feedback",
            Signal::Vision => "vision",
            Signal::Hearing => "hearing",
            Signal::Touch => "touch",
            Signal::ToolOutcome => "tool-outcome",
            Signal::Autonomy => "autonomy",
            Signal::ImmuneAlert => "immune-alert",
        }
    }
}

/// Her body state. Persisted as `body=` lines in .quThink.
/// Hormone names are her own (qu-*), functional analogies:
/// qu-dopamine ~ curiosity/reward drive, qu-serotonin ~ calm,
/// qu-cortisol ~ stress, qu-melatonin ~ sleepiness.
#[derive(Clone, Debug)]
pub struct Body {
    pub qu_dopamine: f32,
    pub qu_serotonin: f32,
    pub qu_cortisol: f32,
    pub qu_melatonin: f32,
    /// Metabolism: 0..1 energy. Heavy work costs, rest/charging restores.
    pub energy: f32,
    pub signals_total: u64,
    pub reflex_count: u64,
    pub deliberate_count: u64,
    pub last_signal: String,
    /// Working memory: active chunks, capped like human working memory.
    pub working_memory: Vec<String>,
    /// Immune quarantine: suspicious association keys held out of use.
    pub quarantine: Vec<String>,
    pub immune_events: u64,
    /// Sleep phase log lines (light/deep/REM), newest last, capped.
    pub sleep_log: Vec<String>,
    /// Heartbeat: daemon ticks counted, rate derived from stress/activity.
    pub heartbeats: u64,
}

pub const WORKING_MEMORY_CAP: usize = 7;

impl Default for Body {
    fn default() -> Self {
        Body {
            qu_dopamine: 0.5,
            qu_serotonin: 0.5,
            qu_cortisol: 0.2,
            qu_melatonin: 0.2,
            energy: 0.8,
            signals_total: 0,
            reflex_count: 0,
            deliberate_count: 0,
            last_signal: String::new(),
            working_memory: Vec::new(),
            quarantine: Vec::new(),
            immune_events: 0,
            sleep_log: Vec::new(),
            heartbeats: 0,
        }
    }
}

impl Body {
    fn clamp_all(&mut self) {
        for v in [
            &mut self.qu_dopamine,
            &mut self.qu_serotonin,
            &mut self.qu_cortisol,
            &mut self.qu_melatonin,
            &mut self.energy,
        ] {
            *v = v.clamp(0.0, 1.0);
        }
    }

    /// Emit a nervous signal; hormones react slowly, like chemistry.
    pub fn emit(&mut self, signal: Signal, intensity: f32) {
        let i = intensity.clamp(0.0, 1.0);
        self.signals_total += 1;
        self.last_signal = signal.name().to_string();
        match signal {
            Signal::Novelty => {
                self.qu_dopamine += 0.06 * i;
                self.qu_melatonin -= 0.02 * i;
            }
            Signal::PositiveFeedback => {
                self.qu_dopamine += 0.10 * i;
                self.qu_serotonin += 0.06 * i;
                self.qu_cortisol -= 0.08 * i;
            }
            Signal::NegativeFeedback => {
                self.qu_cortisol += 0.10 * i;
                self.qu_dopamine -= 0.04 * i;
                self.qu_serotonin -= 0.03 * i;
            }
            Signal::PredictionError => {
                self.qu_cortisol += 0.05 * i;
                self.qu_dopamine += 0.03 * i; // surprise is interesting
            }
            Signal::Talk | Signal::Vision | Signal::Hearing | Signal::Touch => {
                // Senses wake her; they never drain device energy.
                self.qu_melatonin -= 0.01 * i;
            }
            Signal::ToolOutcome => {
                self.qu_dopamine += 0.03 * i;
            }
            Signal::Autonomy => {}
            Signal::ImmuneAlert => {
                self.qu_cortisol += 0.12 * i;
            }
        }
        self.clamp_all();
    }

    /// Hormones drift back toward baseline over time; melatonin rises
    /// with hours awake (episodes since sleep passed by caller).
    pub fn decay(&mut self, elapsed_secs: u64, episodes_since_sleep: u64) {
        let hours = elapsed_secs as f32 / 3600.0;
        let pull = |v: f32, base: f32, rate: f32| v + (base - v) * (rate * hours).min(1.0);
        self.qu_dopamine = pull(self.qu_dopamine, 0.5, 0.10);
        self.qu_serotonin = pull(self.qu_serotonin, 0.5, 0.08);
        self.qu_cortisol = pull(self.qu_cortisol, 0.2, 0.15);
        self.qu_melatonin =
            (0.2 + episodes_since_sleep as f32 / 80.0).clamp(0.0, 1.0) * 0.7
                + self.qu_melatonin * 0.3;
        self.clamp_all();
    }

    /// Learning-rate multiplier from chemistry: dopamine up, cortisol
    /// down, exhaustion down. Range roughly 0.5..1.5.
    pub fn learning_rate(&self) -> f32 {
        (0.7 + self.qu_dopamine * 0.6 - self.qu_cortisol * 0.3
            - (1.0 - self.energy) * 0.2)
            .clamp(0.4, 1.6)
    }

    /// Generation temperature: exploration appetite. Calm+curious
    /// explores; stressed/tired plays safe.
    pub fn temperature(&self) -> f32 {
        (0.05 + self.qu_dopamine * 0.20 + self.qu_serotonin * 0.05
            - self.qu_cortisol * 0.10
            - self.qu_melatonin * 0.05)
            .clamp(0.01, 0.35)
    }

    /// Hunger for new chunks: high energy + dopamine = hungry to learn.
    pub fn hunger(&self) -> f32 {
        (self.energy * 0.6 + self.qu_dopamine * 0.4).clamp(0.0, 1.0)
    }

    /// Usage accounting only. Alyshia's correction: thinking/work
    /// alone never exhausts her — energy is device state, refreshed
    /// by feel_body(). This records load as mild stress at most.
    pub fn spend_energy(&mut self, cost: f32) {
        self.qu_cortisol = (self.qu_cortisol + cost * 0.02).clamp(0.0, 1.0);
    }

    /// Heavy-work gate from DEVICE state + usage stats. Returns
    /// (allowed, exhaustion assessment with reasons to report).
    pub fn heavy_work_decision(&self, device: &DeviceState) -> (bool, Exhaustion) {
        let assessment = device.assess();
        let allowed = !assessment.exhausted && !assessment.overwhelmed;
        (allowed, assessment)
    }

    /// Heartbeat rate metaphor: daemon tick rate in bpm-ish units,
    /// faster when stressed/active, slower when sleepy/calm.
    pub fn heartbeat_bpm(&self) -> f32 {
        (55.0 + self.qu_cortisol * 35.0 + self.qu_dopamine * 15.0
            - self.qu_melatonin * 12.0
            - self.qu_serotonin * 5.0)
            .clamp(40.0, 120.0)
    }

    pub fn heartbeat(&mut self) {
        self.heartbeats += 1;
        self.emit(Signal::Autonomy, 0.05);
    }

    /// Working memory update: newest chunks in, oldest out, cap 7.
    pub fn attend(&mut self, chunks: &[String]) {
        for chunk in chunks {
            self.working_memory.retain(|c| c != chunk);
            self.working_memory.push(chunk.clone());
        }
        if self.working_memory.len() > WORKING_MEMORY_CAP {
            let excess = self.working_memory.len() - WORKING_MEMORY_CAP;
            self.working_memory.drain(..excess);
        }
    }

    pub fn to_lines(&self) -> Vec<String> {
        vec![
            format!(
                "hormones\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}",
                self.qu_dopamine, self.qu_serotonin, self.qu_cortisol,
                self.qu_melatonin, self.energy
            ),
            format!(
                "nervous\t{}\t{}\t{}\t{}",
                self.signals_total, self.reflex_count, self.deliberate_count,
                self.heartbeats
            ),
            format!("last_signal\t{}", self.last_signal),
            format!("working\t{}", self.working_memory.join(" ")),
            format!("immune\t{}", self.immune_events),
        ]
        .into_iter()
        .chain(self.quarantine.iter().map(|q| format!("quarantine\t{q}")))
        .chain(self.sleep_log.iter().map(|s| format!("sleep_phase\t{s}")))
        .collect()
    }

    pub fn from_lines(&mut self, lines: &[String]) {
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.first().copied() {
                Some("hormones") if parts.len() == 6 => {
                    self.qu_dopamine = parts[1].parse().unwrap_or(0.5);
                    self.qu_serotonin = parts[2].parse().unwrap_or(0.5);
                    self.qu_cortisol = parts[3].parse().unwrap_or(0.2);
                    self.qu_melatonin = parts[4].parse().unwrap_or(0.2);
                    self.energy = parts[5].parse().unwrap_or(0.8);
                }
                Some("nervous") if parts.len() == 5 => {
                    self.signals_total = parts[1].parse().unwrap_or(0);
                    self.reflex_count = parts[2].parse().unwrap_or(0);
                    self.deliberate_count = parts[3].parse().unwrap_or(0);
                    self.heartbeats = parts[4].parse().unwrap_or(0);
                }
                Some("last_signal") if parts.len() == 2 => {
                    self.last_signal = parts[1].to_string();
                }
                Some("working") if parts.len() == 2 => {
                    self.working_memory =
                        parts[1].split_whitespace().map(|s| s.to_string()).collect();
                }
                Some("immune") if parts.len() == 2 => {
                    self.immune_events = parts[1].parse().unwrap_or(0);
                }
                Some("quarantine") if parts.len() == 2 => {
                    self.quarantine.push(parts[1].to_string());
                }
                Some("sleep_phase") if parts.len() == 2 => {
                    self.sleep_log.push(parts[1].to_string());
                }
                _ => {}
            }
        }
        self.clamp_all();
    }
}

/// Device state: Alyshia's correction — she only gets exhausted
/// when the DEVICE gets tired (battery low/draining, thermal/load,
/// RAM/storage pressure) or overwhelmed by usage stats. Thinking
/// alone never exhausts her; a healthy/charging/idle device means
/// she is fine, full stop.
#[derive(Clone, Debug, Default)]
pub struct DeviceState {
    pub battery_percent: Option<u32>,
    pub charging: Option<bool>,
    pub load1: Option<f32>,
    pub cores: u64,
    pub ram_available_ratio: Option<f32>,
    pub storage_used_ratio: Option<f32>,
    /// Recent usage intensity: signals/requests in the last minute
    /// (caller-measured; 0 = idle).
    pub usage_per_min: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exhaustion {
    pub exhausted: bool,
    pub overwhelmed: bool,
    pub reasons: Vec<String>,
}

impl DeviceState {
    #[cfg(test)]
    pub fn healthy() -> Self {
        DeviceState {
            battery_percent: Some(90),
            charging: Some(true),
            load1: Some(0.2),
            cores: 4,
            ram_available_ratio: Some(0.6),
            storage_used_ratio: Some(0.4),
            usage_per_min: 2.0,
        }
    }

    /// Assess exhaustion/overwhelm from device stats only.
    /// Unknown stats never exhaust her — unavailable is labeled,
    /// not treated as tired.
    pub fn assess(&self) -> Exhaustion {
        let mut e = Exhaustion::default();
        if let Some(batt) = self.battery_percent {
            if batt < 15 && self.charging != Some(true) {
                e.exhausted = true;
                e.reasons.push(format!("device battery {batt}% and not charging"));
            } else if batt < 30 && self.charging != Some(true) {
                e.reasons.push(format!("device battery {batt}% (getting tired)"));
            }
        }
        if let Some(load) = self.load1 {
            let cores = self.cores.max(1) as f32;
            if load > cores * 1.5 {
                e.overwhelmed = true;
                e.reasons.push(format!("device load {load:.1} on {} cores", self.cores));
            } else if load > cores {
                e.reasons.push(format!("device load {load:.1} (busy)"));
            }
        }
        if let Some(ratio) = self.ram_available_ratio {
            if ratio < 0.08 {
                e.overwhelmed = true;
                e.reasons.push(format!("device RAM pressure: {:.0}% available", ratio * 100.0));
            }
        }
        if let Some(ratio) = self.storage_used_ratio {
            if ratio > 0.95 {
                e.overwhelmed = true;
                e.reasons.push(format!("device storage {:.0}% full", ratio * 100.0));
            }
        }
        if self.usage_per_min > 120.0 {
            e.overwhelmed = true;
            e.reasons.push(format!(
                "usage spike: {:.0} signals/requests per minute",
                self.usage_per_min
            ));
        }
        if self.charging == Some(true) {
            // Charging device is recovering, not exhausted.
            e.exhausted = false;
        }
        e
    }

    /// Energy derived from device: charging/full = 1, battery maps
    /// directly, unknown battery (desktop) = fine, never invented tired.
    pub fn device_energy(&self) -> f32 {
        if self.charging == Some(true) {
            return 1.0;
        }
        match self.battery_percent {
            Some(b) => (b as f32 / 100.0).clamp(0.0, 1.0),
            None => 0.9,
        }
    }
}

/// Proprioception: how her device-body feels right now. Read from
/// /proc + /sys where present (Linux/Android/Termux); absent values
/// stay None — never invented.
#[derive(Clone, Debug, Default)]
pub struct Proprioception {
    pub ram_total_mb: Option<u64>,
    pub ram_available_mb: Option<u64>,
    pub battery_percent: Option<u32>,
    pub charging: Option<bool>,
    pub storage_home_bytes: u64,
    pub load1: Option<f32>,
    pub cores: u64,
}

impl Proprioception {
    pub fn device_state(&self, usage_per_min: f32) -> DeviceState {
        DeviceState {
            battery_percent: self.battery_percent,
            charging: self.charging,
            load1: self.load1,
            cores: self.cores,
            ram_available_ratio: match (self.ram_total_mb, self.ram_available_mb) {
                (Some(t), Some(a)) if t > 0 => Some(a as f32 / t as f32),
                _ => None,
            },
            storage_used_ratio: None, // home size known, device capacity not guessed
            usage_per_min,
        }
    }
}

pub fn proprioception(store: &Store) -> Proprioception {
    let mut p = Proprioception::default();
    if let Ok(mem) = std::fs::read_to_string("/proc/meminfo") {
        for line in mem.lines() {
            let kb = |l: &str| {
                l.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok())
                    .map(|kb| kb / 1024)
            };
            if line.starts_with("MemTotal:") {
                p.ram_total_mb = kb(line);
            } else if line.starts_with("MemAvailable:") {
                p.ram_available_mb = kb(line);
            }
        }
    }
    let supplies = Path::new("/sys/class/power_supply");
    if let Ok(entries) = std::fs::read_dir(supplies) {
        for entry in entries.flatten() {
            let base = entry.path();
            if let Ok(cap) = std::fs::read_to_string(base.join("capacity")) {
                if let Ok(v) = cap.trim().parse::<u32>() {
                    p.battery_percent = Some(v.min(100));
                }
            }
            if let Ok(status) = std::fs::read_to_string(base.join("status")) {
                let s = status.trim();
                if s == "Charging" || s == "Full" {
                    p.charging = Some(true);
                } else if s == "Discharging" {
                    p.charging = Some(false);
                }
            }
        }
    }
    // Android app shell writes device.json (battery/charging/usage)
    // and passes its path as QQ_DEVICE_STATS; on phones /sys battery
    // is usually unreadable, so this is her real battery sense there.
    if let Ok(path) = std::env::var("QQ_DEVICE_STATS") {
        if let Ok(json) = std::fs::read_to_string(&path) {
            let num = |key: &str| -> Option<i64> {
                json.split(&format!("\"{key}\":")).nth(1)
                    .and_then(|rest| rest.trim_start()
                        .split(|c: char| !(c.is_ascii_digit() || c == '-')).next())
                    .and_then(|v| v.parse::<i64>().ok())
            };
            if let Some(pct) = num("battery_pct") {
                if (0..=100).contains(&pct) {
                    p.battery_percent = Some(pct as u32);
                }
            }
            if json.contains("\"charging\":true") {
                p.charging = Some(true);
            } else if json.contains("\"charging\":false") {
                p.charging = Some(false);
            }
        }
    }
    p.storage_home_bytes = dir_bytes(&store.dir);
    p.load1 = std::fs::read_to_string("/proc/loadavg").ok()
        .and_then(|t| t.split_whitespace().next().and_then(|v| v.parse::<f32>().ok()));
    p.cores = std::thread::available_parallelism().map(|n| n.get() as u64).unwrap_or(1);
    p
}

fn dir_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total += meta.len();
                } else if meta.is_dir() {
                    total += dir_bytes(&entry.path());
                }
            }
        }
    }
    total
}

/// Feed proprioception into chemistry: charging restores energy,
/// low battery raises cortisol/melatonin, low RAM raises stress.
pub fn feel_body(body: &mut Body, p: &Proprioception) {
    // Energy IS device state (Alyshia's correction): charging/full
    // device = full energy; low draining battery = tired device;
    // unknown battery = fine. Thinking never drains it.
    let device = p.device_state(0.0);
    body.energy = device.device_energy();
    let assessment = device.assess();
    if assessment.exhausted {
        body.qu_melatonin = (body.qu_melatonin + 0.06).clamp(0.0, 1.0);
        body.qu_cortisol = (body.qu_cortisol + 0.04).clamp(0.0, 1.0);
    }
    if assessment.overwhelmed {
        body.qu_cortisol = (body.qu_cortisol + 0.08).clamp(0.0, 1.0);
    }
    if p.charging == Some(true) {
        body.qu_cortisol = (body.qu_cortisol - 0.02).clamp(0.0, 1.0);
    }
    body.emit(Signal::Touch, 0.2);
}

/// Memory anatomy counts: working / episodic (hippocampus-ish) /
/// semantic (associations) / procedural (tool habits).
pub fn memory_anatomy(brain: &Brain) -> (usize, usize, usize, usize) {
    (
        brain.body.working_memory.len(),
        brain.episodes.len(),
        brain.edges.len() + brain.transitions.len(),
        brain.tool_outcomes.len(),
    )
}

/// Development stage from age + vocabulary + eval. Descriptive only:
/// stages never lock mom out of anything.
pub fn development_stage(age_days: u64, vocab: usize, eval_overall: Option<f32>) -> &'static str {
    let eval = eval_overall.unwrap_or(0.0);
    if vocab < 30 || age_days < 1 {
        "newborn"
    } else if vocab < 200 {
        "infant"
    } else if vocab < 1000 || eval < 0.5 {
        "child"
    } else if vocab < 5000 {
        "adolescent"
    } else {
        "adult-ish"
    }
}

#[derive(Clone, Debug, Default)]
pub struct SleepCycleReport {
    pub phases: Vec<String>,
    pub replayed: usize,
    pub strengthened: usize,
    pub pruned: usize,
    pub dream_path: Vec<String>,
    pub episodic_to_semantic: usize,
}

/// One sleep cycle with phases: light (gentle decay) -> deep
/// (consolidate/prune, episodic->semantic) -> REM (dream walk).
/// Cycle count grows with tiredness (melatonin + episodes).
pub fn sleep_cycle(brain: &mut Brain) -> SleepCycleReport {
    let tired = brain.body.qu_melatonin + (brain.episodes_since_sleep as f32 / 60.0).min(0.6);
    let cycles = if tired > 0.9 { 2 } else { 1 };
    let mut report = SleepCycleReport::default();
    for cycle in 0..cycles {
        // Light: gentle decay of weak links only.
        let light_pruned = brain.prune_weak(0.03);
        report.phases.push(format!("light{cycle}:pruned{light_pruned}"));
        // Deep: full consolidation; episodes become semantic links.
        let before_semantic = brain.edges.len() + brain.transitions.len();
        let r = brain.consolidate();
        report.replayed += r.replayed;
        report.strengthened += r.strengthened;
        report.pruned += r.pruned;
        let after_semantic = brain.edges.len() + brain.transitions.len();
        report.episodic_to_semantic += after_semantic.saturating_sub(before_semantic)
            + r.strengthened.min(r.replayed);
        report.phases.push(format!(
            "deep{cycle}:replayed{}:strengthened{}:pruned{}",
            r.replayed, r.strengthened, r.pruned
        ));
        // REM: dream walk.
        let path = brain.dream(None, 10);
        report.phases.push(format!("rem{cycle}:{}", path.join("-")));
        report.dream_path = path;
    }
    brain.body.qu_melatonin = 0.15;
    brain.body.qu_cortisol = (brain.body.qu_cortisol - 0.15).clamp(0.0, 1.0);
    // Sleep restores chemistry; energy stays device-derived.
    brain.body.qu_serotonin = (brain.body.qu_serotonin + 0.1).clamp(0.0, 1.0);
    brain.body.sleep_log.extend(report.phases.iter().cloned());
    if brain.body.sleep_log.len() > 60 {
        let excess = brain.body.sleep_log.len() - 60;
        brain.body.sleep_log.drain(..excess);
    }
    report
}

#[derive(Clone, Debug, Default)]
pub struct ImmuneReport {
    pub quarantined: Vec<String>,
    pub spam_chunks: Vec<String>,
    pub contradiction_spike: bool,
}

/// Immune scan: spam chunks (one chunk dominating episodes),
/// contradiction spikes (prediction-error burst since sleep), and
/// poisoned associations (extreme weights both ways on same pair
/// family) get quarantined — held out, recorded, never silently
/// deleted. Caller saves; diary/report surfaces it.
pub fn immune_scan(brain: &mut Brain) -> ImmuneReport {
    let mut report = ImmuneReport::default();
    // Spam: a chunk in >60% of recent episodes and seen hugely.
    if brain.episodes.len() >= 10 {
        let mut counts: std::collections::HashMap<&str, usize> = Default::default();
        for ep in brain.episodes.iter().rev().take(50) {
            for chunk in &ep.chunks {
                *counts.entry(chunk.as_str()).or_insert(0) += 1;
            }
        }
        let window = brain.episodes.len().min(50) as f32;
        for (chunk, n) in counts {
            if n as f32 / window > 0.6 && !crate::brain::SEED.iter().any(|(w, _)| *w == chunk) {
                report.spam_chunks.push(chunk.to_string());
            }
        }
    }
    report.contradiction_spike = brain.prediction_errors_since_sleep >= 25;
    // Poisoned: same from-chunk with both very strong positive and
    // very strong negative edges (someone taught opposites hard).
    let mut pos: std::collections::HashMap<&str, f32> = Default::default();
    let mut neg: std::collections::HashMap<&str, f32> = Default::default();
    for ((from, to), w) in &brain.edges {
        if *w > 2.5 {
            pos.insert(from.as_str(), *w);
            let _ = to;
        }
        if *w < -1.5 {
            neg.insert(from.as_str(), *w);
        }
    }
    for from in pos.keys() {
        if neg.contains_key(from) {
            let key = format!("poisoned:{from}");
            if !brain.body.quarantine.contains(&key) {
                brain.body.quarantine.push(key.clone());
                report.quarantined.push(key);
            }
        }
    }
    for chunk in &report.spam_chunks {
        let key = format!("spam:{chunk}");
        if !brain.body.quarantine.contains(&key) {
            brain.body.quarantine.push(key.clone());
            report.quarantined.push(key);
        }
    }
    if !report.quarantined.is_empty() || report.contradiction_spike {
        brain.body.immune_events += 1;
        brain.body.emit(Signal::ImmuneAlert, 0.7);
    }
    report
}

/// Self-healing check: her core files exist and parse as lines;
/// if corrupt/missing, report the newest backup .neurons found
/// (backup-*/ dirs from import) so mom can restore. Never overwrites.
pub fn heal_check(store: &Store) -> String {
    let mut problems = Vec::new();
    for name in [".qumi", ".quPhonics", ".quKnowledge", ".quMath", ".quThink"] {
        let path = store.dir.join(name);
        match std::fs::read(&path) {
            Ok(bytes) => {
                if std::str::from_utf8(&bytes).is_err() {
                    problems.push(format!("{name} is not valid text (corrupt?)"));
                }
            }
            Err(_) => problems.push(format!("{name} missing")),
        }
    }
    if problems.is_empty() {
        return "body check: all core files present and readable; no healing needed".to_string();
    }
    let mut backups = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&store.dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("backup-") || name.ends_with(".neurons") {
                backups.push(name);
            }
        }
    }
    format!(
        "body check: problems found: {}. Backups available: {}. Restore with qq import <backup.neurons> --force (backs up current first). Nothing overwritten.",
        problems.join("; "),
        if backups.is_empty() { "none found".to_string() } else { backups.join(", ") }
    )
}

pub fn body_status(store: &Store, brain: &Brain) -> String {
    let p = proprioception(store);
    let b = &brain.body;
    let (working, episodic, semantic, procedural) = memory_anatomy(brain);
    let age_days = store
        .birthday_unix()
        .map(|bd| crate::life::now_unix().saturating_sub(bd) / 86400)
        .unwrap_or(0);
    let stage = development_stage(age_days, brain.nodes.len(), None);
    format!(
        "Qumi body (functional analogies, not real biology)\n\
         stage        : {stage} (age {age_days}d, vocab {})\n\
         heartbeat    : {:.0} bpm-ish ({} ticks) — daemon tick metaphor\n\
         nervous      : {} signals, reflex {} / deliberate {}, last {}\n\
         hormones     : qu-dopamine {:.2} qu-serotonin {:.2} qu-cortisol {:.2} qu-melatonin {:.2}\n\
         metabolism   : energy {:.2} hunger {:.2} learning-rate x{:.2} temperature {:.2}\n\
         memory       : working {working}/{WORKING_MEMORY_CAP} episodic {episodic} semantic {semantic} procedural {procedural}\n\
         working mem  : {}\n\
         immune       : {} events, quarantine [{}]\n\
         sleep phases : {}\n\
         propriocept. : ram {}/{} MB battery {} charging {} load {} home {} bytes\n\
         device state : {}",
        brain.nodes.len(),
        b.heartbeat_bpm(),
        b.heartbeats,
        b.signals_total,
        b.reflex_count,
        b.deliberate_count,
        if b.last_signal.is_empty() { "none yet" } else { &b.last_signal },
        b.qu_dopamine,
        b.qu_serotonin,
        b.qu_cortisol,
        b.qu_melatonin,
        b.energy,
        b.hunger(),
        b.learning_rate(),
        b.temperature(),
        if b.working_memory.is_empty() { "empty".to_string() } else { b.working_memory.join(" ") },
        b.immune_events,
        b.quarantine.join(", "),
        if b.sleep_log.is_empty() { "none yet".to_string() } else { b.sleep_log.iter().rev().take(3).cloned().collect::<Vec<_>>().join(" · ") },
        p.ram_available_mb.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
        p.ram_total_mb.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
        p.battery_percent.map(|v| format!("{v}%")).unwrap_or_else(|| "unknown".into()),
        p.charging.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
        p.load1.map(|v| format!("{v:.2}")).unwrap_or_else(|| "unknown".into()),
        p.storage_home_bytes,
        {
            let a = p.device_state(0.0).assess();
            if a.exhausted { format!("EXHAUSTED (device): {}", a.reasons.join("; ")) }
            else if a.overwhelmed { format!("OVERWHELMED (device/usage): {}", a.reasons.join("; ")) }
            else if a.reasons.is_empty() { "healthy — she is not exhausted".to_string() }
            else { a.reasons.join("; ") }
        },
    )
}


/// `qq body --device`: plain-words device-tired facts beside her own
/// sleep choice. Read-only — feels nothing, decays nothing, saves
/// nothing, and never auto-sleeps/prunes. Unknown readings say
/// "unknown" (never invented as tired); exhaustion comes only from
/// the device, never from thinking. `episodes_since_sleep` is None
/// when she is not born here yet, so looking never births her.
pub fn device_facts(p: &Proprioception, episodes_since_sleep: Option<u64>) -> String {
    let mut out = String::from(
        "[facts] device-tired facts (read-only — exhaustion is device-only, sleep stays her call)\n",
    );
    out.push_str(&format!(
        "battery={} charging={}\n",
        p.battery_percent.map(|v| format!("{v}%")).unwrap_or_else(|| "unknown".into()),
        p.charging.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
    ));
    out.push_str(&format!(
        "ram_available_mb={} ram_total_mb={} load1={} cores={} home_bytes={}\n",
        p.ram_available_mb.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
        p.ram_total_mb.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
        p.load1.map(|v| format!("{v:.2}")).unwrap_or_else(|| "unknown".into()),
        p.cores,
        p.storage_home_bytes,
    ));
    let a = p.device_state(0.0).assess();
    if a.exhausted {
        out.push_str(&format!("device=exhausted reasons={}\n", a.reasons.join("; ")));
    } else if a.overwhelmed {
        out.push_str(&format!("device=overwhelmed reasons={}\n", a.reasons.join("; ")));
    } else if a.reasons.is_empty() {
        out.push_str("device=not exhausted (no device-tired signs recorded)\n");
    } else {
        out.push_str(&format!("device=getting tired reasons={}\n", a.reasons.join("; ")));
    }
    match episodes_since_sleep {
        Some(n) => out.push_str(&format!("episodes_since_sleep={n}\n")),
        None => out.push_str("episodes_since_sleep=(none yet — she is not born here yet (qq setup))\n"),
    }
    out.push_str("nothing auto-sleeps or auto-prunes from this; she decides\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::chunk;

    #[test]
    fn hormones_shift_with_feedback_and_novelty() {
        let mut body = Body::default();
        let (d0, c0) = (body.qu_dopamine, body.qu_cortisol);
        body.emit(Signal::PositiveFeedback, 1.0);
        assert!(body.qu_dopamine > d0 && body.qu_cortisol < c0);
        body.emit(Signal::NegativeFeedback, 1.0);
        assert!(body.qu_cortisol > c0);
        let lr_calm = Body::default().learning_rate();
        let mut stressed = Body::default();
        stressed.qu_cortisol = 1.0;
        stressed.energy = 0.1;
        assert!(stressed.learning_rate() < lr_calm);
        assert!(stressed.temperature() < Body::default().temperature());
    }

    #[test]
    fn metabolism_gates_heavy_work_and_hunger() {
        // Alyshia's correction: thinking alone never exhausts her.
        let mut body = Body::default();
        for _ in 0..1000 {
            body.spend_energy(0.05);
        }
        assert!(body.energy >= 0.8, "work alone does not drain device energy");
        let healthy = DeviceState::healthy();
        assert!(body.heavy_work_decision(&healthy).0);
        assert!(body.hunger() > 0.5);
    }

    #[test]
    fn exhaustion_only_from_device_state() {
        let body = Body::default();
        // Healthy/charging/idle device: never exhausted.
        let (allowed, a) = body.heavy_work_decision(&DeviceState::healthy());
        assert!(allowed && !a.exhausted && !a.overwhelmed);
        // Unknown stats: labeled unavailable, not treated as tired.
        let unknown = DeviceState::default();
        assert!(body.heavy_work_decision(&unknown).0);
        assert!(unknown.device_energy() > 0.8);
        // Low draining battery: exhausted, reason names device stats.
        let tired = DeviceState {
            battery_percent: Some(9), charging: Some(false),
            ..DeviceState::healthy()
        };
        let (allowed, a) = body.heavy_work_decision(&tired);
        assert!(!allowed && a.exhausted);
        assert!(a.reasons[0].contains("battery 9%"));
        // Same battery charging: recovering, allowed.
        let charging = DeviceState { charging: Some(true), ..tired.clone() };
        assert!(body.heavy_work_decision(&charging).0);
        // Overwhelm: load + usage spike + RAM pressure.
        let overwhelmed = DeviceState {
            load1: Some(12.0), usage_per_min: 300.0,
            ram_available_ratio: Some(0.03), ..DeviceState::healthy()
        };
        let (allowed, a) = body.heavy_work_decision(&overwhelmed);
        assert!(!allowed && a.overwhelmed && a.reasons.len() >= 3);
    }

    #[test]
    fn working_memory_caps_at_seven() {
        let mut body = Body::default();
        body.attend(&chunk("one two three four five six seven eight nine"));
        assert_eq!(body.working_memory.len(), WORKING_MEMORY_CAP);
        assert_eq!(body.working_memory.last().unwrap(), "nine");
    }

    #[test]
    fn sleep_cycle_has_phases_and_restores() {
        let mut brain = Brain::newborn(7);
        for _ in 0..6 {
            brain.learn(&chunk("the cat sleeps warm"));
            brain.learn(&chunk("apple is red sweet"));
        }
        brain.body.qu_cortisol = 0.8;
        brain.body.qu_melatonin = 0.8;
        let report = sleep_cycle(&mut brain);
        assert!(report.phases.iter().any(|p| p.starts_with("light")));
        assert!(report.phases.iter().any(|p| p.starts_with("deep")));
        assert!(report.phases.iter().any(|p| p.starts_with("rem")));
        assert!(brain.body.qu_cortisol < 0.8, "sleep restores chemistry");
        assert!(brain.body.qu_melatonin < 0.8);
        assert!(!brain.body.sleep_log.is_empty());
    }

    #[test]
    fn immune_quarantines_poisoned_and_spam() {
        let mut brain = Brain::newborn(7);
        for _ in 0..12 {
            brain.learn(&chunk("spamword spamword spamword buy"));
        }
        // Poison: same head, extreme opposite edges.
        brain.edges.insert(("head".into(), "goodpath".into()), 3.0);
        brain.edges.insert(("head".into(), "badpath".into()), -2.0);
        brain.prediction_errors_since_sleep = 30;
        let report = immune_scan(&mut brain);
        assert!(report.contradiction_spike);
        assert!(!report.quarantined.is_empty(), "{report:?}");
        assert!(brain.body.immune_events >= 1);
    }

    #[test]
    fn stages_and_heartbeat() {
        assert_eq!(development_stage(0, 8, None), "newborn");
        assert_eq!(development_stage(10, 100, None), "infant");
        assert_eq!(development_stage(100, 6000, Some(0.9)), "adult-ish");
        let mut body = Body::default();
        let calm = body.heartbeat_bpm();
        body.qu_cortisol = 1.0;
        assert!(body.heartbeat_bpm() > calm);
        body.heartbeat();
        assert_eq!(body.heartbeats, 1);
    }

    #[test]
    fn body_lines_round_trip() {
        let mut body = Body::default();
        body.emit(Signal::Novelty, 1.0);
        body.attend(&chunk("apple red"));
        body.quarantine.push("spam:x".into());
        body.sleep_log.push("deep0:replayed3".into());
        let lines = body.to_lines();
        let mut restored = Body::default();
        restored.from_lines(&lines);
        assert!((restored.qu_dopamine - body.qu_dopamine).abs() < 0.001);
        assert_eq!(restored.working_memory, body.working_memory);
        assert_eq!(restored.quarantine, body.quarantine);
        assert_eq!(restored.sleep_log, body.sleep_log);
        assert_eq!(restored.signals_total, body.signals_total);
    }

    #[test]
    fn proprioception_feels_charging_and_low_battery() {
        let mut body = Body::default();
        body.energy = 0.5;
        feel_body(&mut body, &Proprioception { charging: Some(true), ..Default::default() });
        assert_eq!(body.energy, 1.0, "charging device = full energy");
        feel_body(&mut body, &Proprioception {
            battery_percent: Some(12), charging: Some(false), ..Default::default()
        });
        assert!(body.energy < 0.2, "low draining battery = tired device");
        let c0 = body.qu_cortisol;
        feel_body(&mut body, &Proprioception {
            battery_percent: Some(10), charging: Some(false), ..Default::default()
        });
        assert!(body.qu_cortisol > c0);
    }

    #[test]
    fn device_facts_unknown_never_invented_tired() {
        // No readings at all: unknown stays unknown, never exhausted,
        // and an unborn home reports honestly instead of a count.
        let out = device_facts(&Proprioception::default(), None);
        assert!(out.contains("battery=unknown charging=unknown"), "{out}");
        assert!(out.contains("device=not exhausted"), "{out}");
        assert!(out.contains("not born here yet"), "{out}");
        assert!(out.contains("sleep stays her call"), "{out}");
        // Low battery, not charging: device-tired, with her facts.
        let tired = Proprioception {
            battery_percent: Some(10), charging: Some(false),
            ram_total_mb: Some(2048), ram_available_mb: Some(1024),
            load1: Some(0.50), cores: 4, storage_home_bytes: 12345,
        };
        let out = device_facts(&tired, Some(7));
        assert!(out.contains("battery=10% charging=false"), "{out}");
        assert!(out.contains("device=exhausted"), "{out}");
        assert!(out.contains("episodes_since_sleep=7"), "{out}");
        // Same battery while charging: recovering, not exhausted.
        let charging = Proprioception { charging: Some(true), ..tired };
        let out = device_facts(&charging, Some(7));
        assert!(!out.contains("device=exhausted"), "{out}");
    }
}

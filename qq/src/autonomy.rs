//! Her autonomy: she decides, we do not call her own tools.
//!
//! Alyshia's rule (2026-12-23): "We do not call her own tools. Like
//! qq sleep (only for force) she decides to... When in TUI or GUI or
//! in background with systemd or whatever."
//!
//! So `qq sleep` / `qq dream` / `qq nudge` are FORCE-only manual
//! overrides. Normally this engine scores sleep/dream/nudge/
//! scrape-consolidate from her own state — idle time, curiosity,
//! mood, prediction errors, episodes since sleep, time of day —
//! picks the strongest urge above threshold, records the decision
//! with its scores in .quThink, and acts. TUI idle, serve GUI tick,
//! and `qq daemon` all run this same tick.

use crate::brain::{Brain, DecisionRecord, SelfAction};
use crate::life;
use crate::store::Store;

/// Minimum urge score for her to act instead of staying quiet.
pub const ACT_THRESHOLD: f32 = 0.55;

/// Score her urges from her own state. Pure: same state, same scores.
/// `hour_utc` is 0..24 if known (night makes sleep more likely;
/// local timezone is not guessed — UTC hour is a soft hint only).
pub fn decide(brain: &Brain, now: u64, hour_utc: Option<u32>) -> DecisionRecord {
    let idle_secs = if brain.last_talk_unix > 0 {
        now.saturating_sub(brain.last_talk_unix)
    } else {
        0
    };
    let idle_hours = idle_secs as f32 / 3600.0;
    let since_sleep_hours = if brain.last_sleep_unix > 0 {
        now.saturating_sub(brain.last_sleep_unix) as f32 / 3600.0
    } else {
        0.0
    };
    let since_dream_hours = if brain.last_dream_unix > 0 {
        now.saturating_sub(brain.last_dream_unix) as f32 / 3600.0
    } else {
        24.0 // never dreamed: the urge is there, capped below
    };
    let since_nudge_hours = if brain.last_nudge_unix > 0 {
        now.saturating_sub(brain.last_nudge_unix) as f32 / 3600.0
    } else {
        24.0
    };
    let night = match hour_utc {
        Some(h) if h < 6 || h >= 23 => 0.25,
        Some(h) if h >= 21 => 0.12,
        _ => 0.0,
    };

    // Tired: many unconsolidated episodes + prediction errors +
    // long idle / long since sleep + night + low mood.
    // Hormones (v0.5): melatonin + exhaustion raise sleep urge;
    // dopamine raises dream/nudge urges. Functional analogies.
    let sleep_score = brain.body.qu_melatonin * 0.6
        + (1.0 - brain.body.energy) * 0.4
        + (brain.episodes_since_sleep as f32 / 20.0).min(1.2)
        + (brain.prediction_errors_since_sleep as f32 / 30.0).min(0.5)
        + (idle_hours / 12.0).min(0.5)
        + (since_sleep_hours / 24.0).min(0.4)
        + night
        + if brain.mood < -0.3 { 0.15 } else { 0.0 };

    // Dreamy: curious, some idle, hasn't dreamed in a while, but not
    // so tired sleep wins. Needs something to dream about.
    let dream_score = if brain.nodes.len() > crate::brain::SEED.len() {
        brain.curiosity * 0.7 + brain.body.qu_dopamine * 0.2
            + (idle_hours / 6.0).min(0.4)
            + (since_dream_hours / 24.0).min(0.4)
            - (brain.episodes_since_sleep as f32 / 60.0).min(0.3)
    } else {
        0.0
    };

    // Social: curious + her person has been away + not nudged lately.
    // Never nudge-spam: recent nudge kills the urge.
    let nudge_score = if since_nudge_hours < 1.0 {
        0.0
    } else {
        brain.curiosity * 0.5
            + (idle_hours / 4.0).min(0.6)
            + if brain.mood > 0.2 { 0.1 } else { 0.0 }
    };

    // Scraped a lot and hasn't consolidated it: digest what she read
    // (consolidate + rewrite shards) before it blurs.
    let scrape_score = (brain.scrape_episodes_since_sleep as f32 / 8.0).min(1.1)
        + (idle_hours / 12.0).min(0.3);

    let mut action = SelfAction::Quiet;
    let mut best = ACT_THRESHOLD;
    for (candidate, score) in [
        (SelfAction::Sleep, sleep_score),
        (SelfAction::ScrapeConsolidate, scrape_score),
        (SelfAction::Dream, dream_score),
        (SelfAction::Nudge, nudge_score),
    ] {
        if score > best {
            best = score;
            action = candidate;
        }
    }
    // Nothing to consolidate: sleep/scrape urges mean nothing yet.
    if brain.episodes.is_empty()
        && matches!(action, SelfAction::Sleep | SelfAction::ScrapeConsolidate)
    {
        action = SelfAction::Quiet;
    }

    DecisionRecord {
        unix: now,
        action,
        sleep_score,
        dream_score,
        nudge_score,
        scrape_score,
        idle_secs,
        episodes_since_sleep: brain.episodes_since_sleep,
    }
}

/// What she did on a tick, for TUI/GUI/daemon to show. The fragment
/// is generated from her learned patterns; the rest is shell labels.
#[derive(Debug, Clone)]
pub struct TickOutcome {
    pub decision: DecisionRecord,
    pub detail: String,
    pub nudge_fragment: Option<Vec<String>>,
}

/// One autonomy tick: decide from her state, record it, act on it.
/// Returns the outcome; caller saves. `store` is only used to rewrite
/// shards on scrape-consolidate (may be None in pure tests).
pub fn tick(brain: &mut Brain, store: Option<&Store>, now: u64) -> TickOutcome {
    let hour = Some(((now / 3600) % 24) as u32);
    let decision = decide(brain, now, hour);
    brain.last_decision_unix = now;
    brain.decision_log.push(decision.clone());
    if brain.decision_log.len() > 50 {
        let excess = brain.decision_log.len() - 50;
        brain.decision_log.drain(..excess);
    }
    let (detail, nudge_fragment) = match decision.action {
        SelfAction::Sleep => {
            let r = crate::body::sleep_cycle(brain);
            (
                format!(
                    "she chose sleep (phases {}; replayed {}, strengthened {}, pruned {})",
                    r.phases.join(" -> "), r.replayed, r.strengthened, r.pruned
                ),
                None,
            )
        }
        SelfAction::ScrapeConsolidate => {
            let r = brain.consolidate();
            let mut detail = format!(
                "she chose to digest what she scraped (replayed {}, pruned {})",
                r.replayed, r.pruned
            );
            if let Some(store) = store {
                if let Ok(shards) = life::write_shards(store, brain) {
                    detail.push_str(&format!("; rewrote {} shards", shards.len()));
                }
            }
            (detail, None)
        }
        SelfAction::Dream => {
            let path = brain.dream(None, 10);
            if path.len() > 1 {
                (format!("she chose to dream: {}", path.join(" → ")), None)
            } else {
                ("she wanted to dream but had nothing yet".to_string(), None)
            }
        }
        SelfAction::Nudge => match brain.nudge(now) {
            Some(fragment) => ("she chose to nudge".to_string(), Some(fragment)),
            None => ("she considered nudging, stayed quiet".to_string(), None),
        },
        SelfAction::Quiet => ("she chose quiet".to_string(), None),
    };
    TickOutcome {
        decision,
        detail,
        nudge_fragment,
    }
}

/// `qq daemon`: background presence. Foreground loop (systemd /
/// Termux:Boot supervise it); every tick she decides for herself.
/// State is saved after every tick, so Ctrl-C / kill loses nothing —
/// there is no signal handler in std, and none is faked.
#[allow(dead_code)] // exercised by tests; main uses daemon_with_qbits
pub fn daemon(store: &Store, tick_secs: u64, max_ticks: Option<u64>) -> std::io::Result<()> {
    if !store.is_born() {
        store.setup()?;
    }
    let mut brain = store.load()?;
    println!(
        "qq daemon — Qumi lives in the background and decides for herself (tick {}s{}). Ctrl-C to stop; state saves every tick.",
        tick_secs,
        max_ticks.map(|n| format!(", {n} ticks")).unwrap_or_default()
    );
    let mut ticks = 0u64;
    loop {
        let now = life::now_unix();
        // Due automation her person scheduled still runs; her own
        // sleep/dream/nudge are hers to choose below.
        if let Ok(reports) = life::run_due_tasks(store, &mut brain, now) {
            for report in reports {
                println!("[{now}] automation: {report}");
            }
        }
            brain.body.heartbeat();
        let outcome = tick(&mut brain, Some(store), now);
        let d = &outcome.decision;
        println!(
            "[{}] she decided: {} (sleep {:.2} dream {:.2} nudge {:.2} scrape {:.2}; idle {}s, {} episodes since sleep) — {}",
            d.unix,
            d.action.name(),
            d.sleep_score,
            d.dream_score,
            d.nudge_score,
            d.scrape_score,
            d.idle_secs,
            d.episodes_since_sleep,
            outcome.detail
        );
        if let Some(fragment) = &outcome.nudge_fragment {
            println!("Qumi: {}", fragment.join(" "));
        }
        store.save(&brain)?;
        ticks += 1;
        if max_ticks.map(|n| ticks >= n).unwrap_or(false) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(tick_secs.max(1)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::chunk;

    fn taught_brain() -> Brain {
        let mut brain = Brain::newborn(42);
        for _ in 0..5 {
            brain.learn(&chunk("the cat sleeps"));
            brain.learn(&chunk("apple is red"));
        }
        brain
    }

    #[test]
    fn tired_with_many_episodes_chooses_sleep() {
        let mut brain = taught_brain();
        brain.episodes_since_sleep = 40;
        brain.prediction_errors_since_sleep = 20;
        brain.last_talk_unix = 1_000;
        brain.curiosity = 0.3;
        let d = decide(&brain, 1_000 + 8 * 3600, Some(2));
        assert_eq!(d.action, SelfAction::Sleep, "{d:?}");
        assert!(d.sleep_score > d.dream_score);
    }

    #[test]
    fn curious_and_idle_chooses_dream_or_nudge_not_sleep() {
        let mut brain = taught_brain();
        brain.episodes_since_sleep = 2;
        brain.prediction_errors_since_sleep = 0;
        brain.curiosity = 0.95;
        brain.last_talk_unix = 1_000;
        brain.last_sleep_unix = 1_000 + 3600;
        let d = decide(&brain, 1_000 + 5 * 3600, Some(14));
        assert!(
            matches!(d.action, SelfAction::Dream | SelfAction::Nudge),
            "{d:?}"
        );
    }

    #[test]
    fn fresh_and_recent_is_quiet() {
        let mut brain = Brain::newborn(1);
        brain.curiosity = 0.2;
        brain.last_talk_unix = 10_000;
        let d = decide(&brain, 10_060, Some(12));
        assert_eq!(d.action, SelfAction::Quiet, "{d:?}");
    }

    #[test]
    fn scraped_a_lot_chooses_scrape_consolidate() {
        let mut brain = taught_brain();
        brain.scrape_episodes_since_sleep = 12;
        brain.episodes_since_sleep = 12;
        brain.curiosity = 0.2;
        brain.last_talk_unix = 1_000;
        let d = decide(&brain, 1_000 + 3600, Some(14));
        assert_eq!(d.action, SelfAction::ScrapeConsolidate, "{d:?}");
    }

    #[test]
    fn tick_acts_and_records_decision() {
        let mut brain = taught_brain();
        brain.episodes_since_sleep = 40;
        brain.last_talk_unix = 1_000;
        let outcome = tick(&mut brain, None, 1_000 + 8 * 3600);
        assert_eq!(outcome.decision.action, SelfAction::Sleep);
        assert_eq!(brain.episodes_since_sleep, 0, "sleep reset her counters");
        assert_eq!(brain.decision_log.len(), 1);
        assert_eq!(brain.last_decision_unix, 1_000 + 8 * 3600);
    }

    #[test]
    fn daemon_ticks_and_logs_decisions() {
        let dir = std::env::temp_dir().join(format!("qumi-daemon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        for _ in 0..10 {
            brain.learn(&chunk("the cat sleeps"));
        }
        brain.episodes_since_sleep = 40;
        brain.last_talk_unix = life::now_unix().saturating_sub(8 * 3600);
        store.save(&brain).unwrap();

        daemon(&store, 1, Some(2)).unwrap();
        let reborn = store.load().unwrap();
        assert!(reborn.decision_log.len() >= 2, "{:?}", reborn.decision_log.len());
        assert_eq!(reborn.decision_log[0].action, SelfAction::Sleep);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn setup_generates_systemd_and_termux_files_not_installed() {
        let dir = std::env::temp_dir().join(format!("qumi-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        let report = store.setup().unwrap();
        assert!(report.contains("qumi.service"), "{report}");
        let unit = std::fs::read_to_string(dir.join("qumi.service")).unwrap();
        assert!(unit.contains("[Service]"));
        assert!(unit.contains("daemon --data-dir"));
        assert!(unit.contains("Restart=on-failure"));
        let boot = std::fs::read_to_string(dir.join("termux-boot-qumi.sh")).unwrap();
        assert!(boot.contains("Termux:Boot"));
        assert!(boot.contains("daemon --data-dir"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

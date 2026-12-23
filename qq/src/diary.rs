//! Qumi's diary, from her own structured state (.quThink, episodes,
//! dreams, decisions). Entries are dated, append-only, capped/rotated.
//!
//! Honesty rule: system facts are labeled `[facts]` and her generated
//! fragments are labeled `[Qumi fragment]` — no scripted prose
//! templates pretending to be her words.

use crate::brain::Brain;
use crate::life::now_unix;
use crate::store::{format_date, Store};
use std::path::PathBuf;

const MAX_ENTRIES: usize = 100;

fn diary_path(store: &Store) -> PathBuf {
    store.dir.join("diary.txt")
}

/// Build one diary entry from her current state. Facts are structured
/// key=value lines; the fragment is generated from learned patterns
/// (dream walk / nudge), or honestly absent when she has none yet.
pub fn build_entry(brain: &mut Brain, now: u64) -> String {
    let mut entry = String::new();
    entry.push_str(&format!("--- {} (unix {})\n", format_date(now), now));
    entry.push_str("[facts]\n");
    entry.push_str(&format!(
        "mood={:.2} curiosity={:.2} chunks={} associations={} exchanges={}\n",
        brain.mood,
        brain.curiosity,
        brain.nodes.len(),
        brain.edges.len(),
        brain.exchanges
    ));
    entry.push_str(&format!(
        "episodes={} episodes_since_sleep={} prediction_errors={}\n",
        brain.episodes.len(),
        brain.episodes_since_sleep,
        brain.prediction_errors
    ));
    entry.push_str(&format!(
        "hormones qu-dopamine={:.2} qu-serotonin={:.2} qu-cortisol={:.2} qu-melatonin={:.2} energy={:.2} heartbeat={:.0}bpm-ish\n",
        brain.body.qu_dopamine, brain.body.qu_serotonin, brain.body.qu_cortisol,
        brain.body.qu_melatonin, brain.body.energy, brain.body.heartbeat_bpm()
    ));
    if !brain.body.sleep_log.is_empty() {
        entry.push_str(&format!(
            "sleep_phases={}\n",
            brain.body.sleep_log.iter().rev().take(6).cloned().collect::<Vec<_>>().join(" · ")
        ));
    }
    if let Some(last) = brain.episodes.last() {
        entry.push_str(&format!(
            "last_episode={} via {} chunks={}\n",
            format_date(last.unix),
            last.source,
            last.chunks.join(" ")
        ));
    }
    let shares: Vec<String> = brain
        .episodes
        .iter()
        .filter(|e| e.source.starts_with("qbit:"))
        .map(|e| e.source.clone())
        .collect();
    if !shares.is_empty() {
        entry.push_str(&format!("qbit_shares={}\n", shares.join(",")));
    }
    if !brain.sources.is_empty() {
        entry.push_str(&format!("scrape_sources={}\n", brain.sources.join(",")));
    }
    if let Some(decision) = brain.decision_log.last() {
        entry.push_str(&format!(
            "last_decision={} sleep={:.2} dream={:.2} nudge={:.2} scrape={:.2}\n",
            decision.action.name(),
            decision.sleep_score,
            decision.dream_score,
            decision.nudge_score,
            decision.scrape_score
        ));
    }
    if let Some(dream) = brain.dream_log.last() {
        entry.push_str(&format!("last_dream={}\n", dream.join(" → ")));
    }
    // Her fragment: generated, labeled. Dream walk if she can,
    // nudge fragment otherwise, honest absence if neither.
    let fragment = {
        let dream = brain.dream(None, 8);
        if dream.len() > 1 {
            Some(dream)
        } else {
            brain.nudge(now)
        }
    };
    match fragment {
        Some(fragment) => {
            entry.push_str(&format!("[Qumi fragment] {}\n", fragment.join(" ")));
        }
        None => {
            entry.push_str("[Qumi fragment] (none yet — she has no patterns to generate from)\n");
        }
    }
    entry
}

/// Append an entry, rotating to the newest MAX_ENTRIES.
pub fn append_entry(store: &Store, entry: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(&store.dir)?;
    let path = diary_path(store);
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let mut entries: Vec<String> = existing
        .split("\n--- ")
        .filter(|e| !e.trim().is_empty())
        .map(|e| {
            if e.starts_with("--- ") {
                e.to_string()
            } else {
                format!("--- {e}")
            }
        })
        .collect();
    entries.push(entry.trim_end().to_string());
    if entries.len() > MAX_ENTRIES {
        let excess = entries.len() - MAX_ENTRIES;
        entries.drain(..excess);
    }
    let text = entries.join("\n") + "\n";
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
}

/// `qq diary`: write today's entry from her state, show recent ones.
pub fn diary(store: &Store, brain: &mut Brain, show: usize) -> std::io::Result<String> {
    let entry = build_entry(brain, now_unix());
    append_entry(store, &entry)?;
    store.save(brain)?;
    let text = std::fs::read_to_string(diary_path(store)).unwrap_or_default();
    let entries: Vec<&str> = text
        .split("\n--- ")
        .filter(|e| !e.trim().is_empty())
        .collect();
    let start = entries.len().saturating_sub(show.max(1));
    let mut out = String::new();
    for (i, e) in entries[start..].iter().enumerate() {
        if i > 0 || start > 0 {
            out.push_str("--- ");
        }
        out.push_str(e);
        if !e.ends_with('\n') {
            out.push('\n');
        }
    }
    Ok(out)
}

/// Read recent entries without writing (GUI section).
#[allow(dead_code)] // GUI/tests
pub fn read_diary(store: &Store, show: usize) -> String {
    let text = std::fs::read_to_string(diary_path(store)).unwrap_or_default();
    if text.trim().is_empty() {
        return "(no diary entries yet — qq diary writes the first)".to_string();
    }
    let entries: Vec<&str> = text
        .split("\n--- ")
        .filter(|e| !e.trim().is_empty())
        .collect();
    let start = entries.len().saturating_sub(show.max(1));
    entries[start..].join("\n--- ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::chunk;

    #[test]
    fn diary_entry_facts_vs_fragment_and_persistence() {
        let dir = std::env::temp_dir().join(format!("qumi-diary-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        for _ in 0..5 {
            brain.learn(&chunk("the cat sleeps"));
            brain.learn(&chunk("apple is red"));
        }
        brain.learn_with_source(&chunk("moon bright"), "qbit:pip");
        let _ = crate::autonomy::tick(&mut brain, Some(&store), now_unix());

        let out = diary(&store, &mut brain, 5).unwrap();
        assert!(out.contains("[facts]"), "{out}");
        assert!(out.contains("[Qumi fragment]"), "{out}");
        assert!(out.contains("qbit_shares=qbit:pip"), "{out}");
        assert!(out.contains("mood="), "{out}");
        // Persisted append-only; second entry appends.
        let out2 = diary(&store, &mut brain, 5).unwrap();
        assert_eq!(out2.matches("[facts]").count(), 2, "{out2}");
        assert!(read_diary(&store, 1).contains("[facts]"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! QBits — Qumi's siblings, inspired by Grok Bot, named like quantum
//! bits. A QBit is a small sibling brain spawned from Qumi: its own
//! data dir under her home (`qbits/<name>/`, own `.qu*` files), seeded
//! from a slice of Qumi's knowledge or blank with the pos/neg seed,
//! own mood/curiosity/interest, learning independently.
//!
//! Alyshia's correction, canonical: QBits are OFF by default — only
//! if the user enabled them on their device during setup
//! (`qq setup --qbits`, interactive prompt, or `qbits_enabled=true`
//! in .qumi-config). No spawn/share/daemon-tick unless enabled.
//! Disabling later leaves existing QBit data untouched, never deleted.
//!
//! Quantum flavor, honest: a QBit holds multiple candidate
//! continuations with weights — a superposition-ish distribution —
//! until feedback collapses it toward one. Stats expose that
//! distribution. This is not quantum computing and never claims to be.
//!
//! Sharing is sibling teaching only on explicit mom command
//! (`qq qbit share`): strongest chunks/transitions move QBit -> Qumi
//! and Qumi -> QBit, recorded as episodes, reported, never silent.

use crate::brain::{Brain, Node};
#[cfg(test)]
use crate::brain::SEED;
use crate::chunker::chunk;
use crate::neurons;
use crate::store::Store;
use std::path::PathBuf;

pub fn qbits_enabled(store: &Store) -> bool {
    store.config_get("qbits_enabled").as_deref() == Some("true")
}

pub fn require_enabled(store: &Store) -> Result<(), String> {
    if qbits_enabled(store) {
        Ok(())
    } else {
        Err(
            "QBits are off on this device. They only exist if enabled during setup: \
             run `qq setup --qbits` (or set qbits_enabled=true in .qumi-config). \
             Existing QBit data, if any, is left untouched."
                .to_string(),
        )
    }
}

pub fn qbit_dir(store: &Store, name: &str) -> PathBuf {
    store.dir.join("qbits").join(name)
}

pub fn qbit_store(store: &Store, name: &str) -> Store {
    Store::new(qbit_dir(store, name))
}

fn valid_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 32
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!(
            "QBit name {name:?} must be 1-32 chars of letters/digits/-/_"
        ));
    }
    Ok(())
}

pub fn list_qbits(store: &Store) -> Vec<String> {
    let dir = store.dir.join("qbits");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().join(".qumi").exists())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Spawn a sibling. `--from-topic <chunk>`: seeded from Qumi's
/// strongest associations/transitions touching that chunk (her slice
/// of knowledge). `--blank`: pos/neg seed only, like Qumi at birth.
pub fn spawn(
    store: &Store,
    qumi: &Brain,
    name: &str,
    from_topic: Option<&str>,
) -> Result<String, String> {
    require_enabled(store)?;
    valid_name(name)?;
    let qstore = qbit_store(store, name);
    if qstore.is_born() {
        return Err(format!(
            "QBit {name:?} already lives at {} — spawn refuses to overwrite a sibling",
            qstore.dir.display()
        ));
    }
    qstore.setup().map_err(|e| e.to_string())?;
    // Her own identity file says whose sibling she is.
    let _ = std::fs::write(
        qstore.dir.join(".qumi"),
        format!(
            "name={name}\nkind=qbit\nsibling-of=Qumi\nversion=0.3.0\nbirthday_unix={}\nbirthday={}\nseed={}\n",
            crate::life::now_unix(),
            crate::store::format_date(crate::life::now_unix()),
            from_topic
                .map(|t| format!("slice-of-qumi:{t}"))
                .unwrap_or_else(|| "positive-negative-words".to_string())
        ),
    );
    // QBits inherit the device config basics, not Qumi's tasks/tools.
    let _ = qstore.config_set("qbits_enabled", "false");

    let mut qbit = Brain::newborn(0x5142_4954 ^ neurons::fnv1a64(name.as_bytes()));
    let mut seeded_edges = 0usize;
    let mut seeded_transitions = 0usize;
    if let Some(topic) = from_topic {
        let topic = topic.to_ascii_lowercase();
        // Strongest associations touching the topic slice.
        let mut edges: Vec<_> = qumi
            .edges
            .iter()
            .filter(|((from, to), w)| (from == &topic || to == &topic) && **w > 0.02)
            .collect();
        edges.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
        for ((from, to), w) in edges.iter().take(64) {
            for chunk_name in [from, to] {
                if let Some(node) = qumi.nodes.get(chunk_name) {
                    qbit.nodes.entry((*chunk_name).clone()).or_insert(Node::new(node.interest, 0));
                }
            }
            qbit.edges.insert(((*from).clone(), (*to).clone()), **w);
            seeded_edges += 1;
        }
        let mut transitions: Vec<_> = qumi
            .transitions
            .iter()
            .filter(|((a, b, next), w)| {
                (a == &topic || b == &topic || next == &topic) && **w > 0.02
            })
            .collect();
        transitions.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
        for ((a, b, next), w) in transitions.iter().take(64) {
            for chunk_name in [a, b, next] {
                if let Some(node) = qumi.nodes.get(chunk_name) {
                    qbit.nodes.entry((*chunk_name).clone()).or_insert(Node::new(node.interest, 0));
                }
            }
            qbit.transitions
                .insert(((*a).clone(), (*b).clone(), (*next).clone()), **w);
            seeded_transitions += 1;
        }
        // Second hop: edges among slice chunks (is -> red) come too,
        // or the slice can't actually speak.
        let slice: std::collections::HashSet<String> = qbit.nodes.keys().cloned().collect();
        let mut hop: Vec<_> = qumi
            .edges
            .iter()
            .filter(|((from, to), w)| {
                slice.contains(from) && slice.contains(to) && **w > 0.02
            })
            .collect();
        hop.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
        for ((from, to), w) in hop.iter().take(64) {
            if qbit
                .edges
                .insert(((*from).clone(), (*to).clone()), **w)
                .is_none()
            {
                seeded_edges += 1;
            }
        }
        // Compounds inside the slice come along.
        for (compound, (left, right)) in &qumi.compounds {
            if left == &topic || right == &topic {
                qbit.compounds
                    .insert(compound.clone(), (left.clone(), right.clone()));
                qbit.nodes.entry(compound.clone()).or_insert(Node::new(0.3, 0));
                // Wire compound like brain merging does: outgoing
                // from right part, incoming to left part.
                let outgoing: Vec<(String, f32)> = qbit
                    .edges
                    .iter()
                    .filter(|((from, _), w)| from == right && **w > 0.02)
                    .map(|((_, to), w)| (to.clone(), *w))
                    .collect();
                for (to, w) in outgoing {
                    qbit.edges.insert((compound.clone(), to), w);
                }
                let incoming: Vec<(String, f32)> = qbit
                    .edges
                    .iter()
                    .filter(|((_, to), w)| to == left && **w > 0.02)
                    .map(|((from, _), w)| (from.clone(), *w))
                    .collect();
                for (from, w) in incoming {
                    qbit.edges.insert((from, compound.clone()), w);
                }
            }
        }
        qbit.curiosity = (qumi.curiosity * 0.8).clamp(0.05, 1.0);
        qbit.mood = qumi.mood * 0.5;
    }
    qstore.save(&qbit).map_err(|e| e.to_string())?;
    Ok(format!(
        "spawned QBit {name} at {} ({} chunks, {} associations, {} transitions seeded{})",
        qstore.dir.display(),
        qbit.nodes.len(),
        seeded_edges,
        seeded_transitions,
        from_topic
            .map(|t| format!(" from Qumi's {t:?} slice"))
            .unwrap_or_else(|| " blank, pos/neg seed only".to_string())
    ))
}

pub fn load_qbit(store: &Store, name: &str) -> Result<(Store, Brain), String> {
    require_enabled(store)?;
    valid_name(name)?;
    let qstore = qbit_store(store, name);
    if !qstore.is_born() {
        return Err(format!(
            "no QBit named {name:?} — spawn one: qq qbit spawn {name} [--from-topic <chunk>|--blank]"
        ));
    }
    let brain = qstore.load().map_err(|e| e.to_string())?;
    Ok((qstore, brain))
}

/// Talk to / teach a QBit: same learning as Qumi, its own brain.
pub fn say(store: &Store, name: &str, text: &str) -> Result<Vec<String>, String> {
    let (qstore, mut qbit) = load_qbit(store, name)?;
    let chunks = chunk(text);
    let generated = qbit.respond_to(&chunks, "talk");
    let reply = qbit.expand_compounds(&generated);
    qstore.save(&qbit).map_err(|e| e.to_string())?;
    Ok(reply)
}

/// Superposition-ish candidate distribution for a context: multiple
/// candidate continuations held with weights until feedback collapses
/// toward one. Grounded in her weights — not quantum computing.
pub fn candidate_distribution(brain: &Brain, context: &[String]) -> Vec<(String, f32)> {
    // Reuse prediction machinery indirectly: score edges/transitions
    // from the last context chunk, normalized to a distribution.
    let mut scores: std::collections::HashMap<String, f32> = std::collections::HashMap::new();
    if let Some(last) = context.last() {
        for ((from, to), w) in &brain.edges {
            if from == last && *w > 0.02 {
                *scores.entry(to.clone()).or_insert(0.0) += *w;
            }
        }
        if context.len() >= 2 {
            let a = &context[context.len() - 2];
            for ((pa, pb, next), w) in &brain.transitions {
                if pa == a && pb == last && *w > 0.02 {
                    *scores.entry(next.clone()).or_insert(0.0) += *w * 1.6;
                }
            }
        }
    }
    let total: f32 = scores.values().sum();
    let mut out: Vec<(String, f32)> = scores
        .into_iter()
        .map(|(name, w)| (name, if total > 0.0 { w / total } else { 0.0 }))
        .collect();
    out.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    out.truncate(8);
    out
}

/// `qq qbit stats <name> --tiny`: that sibling's own one
/// counts-only line under its own name — never Qumi's, never ranked
/// against her or other QBits. Read-only: load, report, save
/// nothing; an unknown sibling is refused, never born to report.
pub fn tiny_stats(store: &Store, name: &str) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    Ok(qbit.tiny_stats_named(name))
}

/// `qq qbit stats <name> --sequence-health`: that sibling's own
/// counts-only sequence-step health under its own name — never
/// Qumi's, never ranked against her or other QBits. Read-only:
/// load, report, save nothing; unknown sibling refused, never born.
pub fn sequence_health(store: &Store, name: &str) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    Ok(qbit.sequence_health_named(Some(name)))
}

/// `qq qbit stats <name> --link-health`: that sibling's own
/// counts-only association-link health under its own name — never
/// Qumi's, never ranked against her or other QBits. Read-only:
/// load, report, save nothing; unknown sibling refused, never born.
pub fn link_health(store: &Store, name: &str) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    Ok(qbit.link_health_named(Some(name)))
}

pub fn stats(store: &Store, name: &str) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    // Its strongest context shows the superposition distribution.
    let mut contexts: Vec<(String, f32)> = qbit
        .edges
        .iter()
        .map(|((from, _), w)| (from.clone(), *w))
        .collect();
    contexts.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let distribution = contexts
        .first()
        .map(|(head, _)| {
            let dist = candidate_distribution(&qbit, std::slice::from_ref(head));
            format!(
                "  superposition after {head:?}: {}\n",
                dist.iter()
                    .map(|(c, p)| format!("{c} {:.0}%", p * 100.0))
                    .collect::<Vec<_>>()
                    .join(" · ")
            )
        })
        .unwrap_or_else(|| "  superposition: nothing learned yet\n".to_string());
    Ok(format!(
        "QBit {name} (Qumi's sibling)\n  birthday     : {} ({})\n  chunks known : {}\n  associations : {}\n  transitions  : {}\n  compounds    : {}\n  exchanges    : {}\n  mood         : {:.2}\n  curiosity    : {:.2}\n  episodes     : {}\n  {}\n{}",
        _qstore.birthday_unix().map(crate::store::format_date).unwrap_or_else(|| "unknown".into()),
        _qstore.birthday_unix().map(|b| crate::store::age_text(b, crate::life::now_unix())).unwrap_or_else(|| "age unknown".into()),
        qbit.nodes.len(),
        qbit.edges.len(),
        qbit.transitions.len(),
        qbit.compounds.len(),
        qbit.exchanges,
        qbit.mood,
        qbit.curiosity,
        qbit.episodes.len(),
        qbit.qbit_memory_estimate_line(),
        distribution
    ))
}

/// `qq qbit play <name> tug-of-war [guess]`: the sibling's own
/// tug-of-war round, from its own links only — never Qumi's, never
/// ranked against her or other QBits. Read-only: guessing teaches
/// and changes nothing, and nothing is shared either way.
/// `qq qbit check-links <name>`: that sibling's own read-only
/// link-integrity counts, under its own name — never Qumi's,
/// never ranked against her or other QBits. Nothing repaired,
/// pruned, taught, saved, or shared.
pub fn check_links(store: &Store, name: &str) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    Ok(format!(
        "QBit {name} link check (its own links only, no ranking)\n{}",
        qbit.check_links().render()
    ))
}

/// `qq qbit rhythm <name> [--limit N]`: that sibling's own per-day
/// chat/sleep facts from its own logs, under its own name — never
/// Qumi's, never ranked against her or other QBits. Read-only:
/// writes no diary entry, saves no brain, forces no sleep/dream/
/// nudge, shares nothing. No streaks, no guilt.
pub fn rhythm(store: &Store, name: &str, limit: usize) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    Ok(format!(
        "QBit {name} rhythm (its own days only, no ranking)\n{}",
        crate::diary::rhythm(&qbit, limit)
    ))
}

/// `qq qbit hubs <name> [--limit N]`: that sibling's own most-connected
/// chunks, under its own name — never Qumi's, never ranked against her
/// or other QBits. Read-only: a hub is a fact, not a favorite; nothing
/// is linked, pruned, taught, saved, or shared.
pub fn hubs(store: &Store, name: &str, limit: usize) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    let hubs = qbit.hub_chunks(limit.clamp(1, 100));
    let mut out = format!("QBit {name} hub chunks (its own links only, no ranking)\n");
    if hubs.is_empty() {
        out.push_str("  none yet \u{2014} no chunk has a recorded link yet\n");
    }
    for (chunk, neighbors, strength, seen, importance) in hubs {
        out.push_str(&format!(
            "  {chunk} \u{b7} {neighbors} neighbors \u{b7} link strength {strength:.2} \u{b7} seen {seen}x \u{b7} importance {importance:.2}\n"
        ));
    }
    out.push_str("[facts] most-connected first, read-only \u{2014} teach around them, nothing auto-linked or pruned\n");
    Ok(out)
}

pub fn play_tug_of_war(store: &Store, name: &str, guess: Option<&str>) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    let hint = format!("qq qbit play {name} tug-of-war <chunk>");
    Ok(format!(
        "QBit {name} (its own links only, no ranking)\n{}",
        qbit.tug_of_war_play_hint(guess, &hint)
    ))
}

/// Read-only next-word game over the sibling's own recorded
/// sequences only, under its own name — no ranking vs Qumi or
/// other QBits, guessing teaches/changes nothing, sharing stays
/// permission-only. Unknown/disabled siblings refuse, never born.
pub fn play_next_word(store: &Store, name: &str, guess: Option<&str>) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    let hint = format!("qq qbit play {name} next-word <chunk>");
    Ok(format!(
        "QBit {name} (its own sequences only, no ranking)\n{}",
        qbit.next_word_play_hint(guess, &hint)
    ))
}

/// Read-only prev-or-next game over the sibling's own recorded
/// sequences only, under its own name — no ranking vs Qumi or
/// other QBits, guessing teaches/changes nothing, sharing stays
/// permission-only. Unknown/disabled siblings refuse, never born.
pub fn play_prev_or_next(store: &Store, name: &str, guess: Option<&str>) -> Result<String, String> {
    let (_qstore, qbit) = load_qbit(store, name)?;
    let hint = format!("qq qbit play {name} prev-or-next");
    Ok(format!(
        "QBit {name} (its own sequences only, no ranking)\n{}",
        qbit.prev_or_next_play_hint(guess, &hint)
    ))
}

#[derive(Debug, Default)]
pub struct ShareReport {
    pub qbit_to_qumi_edges: usize,
    pub qbit_to_qumi_transitions: usize,
    pub qumi_to_qbit_edges: usize,
    pub qumi_to_qbit_transitions: usize,
    pub top_shared: Vec<String>,
}

/// Sibling teaching, explicit mom command only. Strongest learned
/// chunks/transitions move both ways at reduced weight (teaching,
/// not overwriting); conflicts resolve through existing thinker
/// weights. Recorded as episodes; reported, never silent.
pub fn share(store: &Store, qumi: &mut Brain, name: &str) -> Result<ShareReport, String> {
    require_enabled(store)?;
    let (qstore, mut qbit) = load_qbit(store, name)?;
    let mut report = ShareReport::default();

    // QBit -> Qumi: its strongest associations/transitions.
    let mut edges: Vec<_> = qbit.edges.iter().filter(|(_, w)| **w > 0.1).collect();
    edges.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut taught_chunks: Vec<String> = Vec::new();
    for ((from, to), w) in edges.iter().take(48) {
        for chunk_name in [from, to] {
            qumi.nodes.entry((*chunk_name).clone()).or_insert(Node::new(0.3, 0));
        }
        let key = ((*from).clone(), (*to).clone());
        let entry = qumi.edges.entry(key).or_insert(0.0);
        *entry = (*entry + **w * 0.6).clamp(-3.0, 5.0);
        report.qbit_to_qumi_edges += 1;
        if taught_chunks.len() < 8 && !taught_chunks.contains(to) {
            taught_chunks.push((*to).clone());
        }
    }
    let mut transitions: Vec<_> = qbit
        .transitions
        .iter()
        .filter(|(_, w)| **w > 0.1)
        .collect();
    transitions.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
    for ((a, b, next), w) in transitions.iter().take(48) {
        for chunk_name in [a, b, next] {
            qumi.nodes.entry((*chunk_name).clone()).or_insert(Node::new(0.3, 0));
        }
        let key = ((*a).clone(), (*b).clone(), (*next).clone());
        let entry = qumi.transitions.entry(key).or_insert(0.0);
        *entry = (*entry + **w * 0.6).clamp(-3.0, 5.0);
        report.qbit_to_qumi_transitions += 1;
    }
    if !taught_chunks.is_empty() {
        qumi.learn_with_source(&taught_chunks, &format!("qbit:{name}"));
    }

    // Qumi -> QBit: her strongest, same gentle teaching weight.
    let mut edges: Vec<_> = qumi.edges.iter().filter(|(_, w)| **w > 0.1).collect();
    edges.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut taught_back: Vec<String> = Vec::new();
    for ((from, to), w) in edges.iter().take(48) {
        for chunk_name in [from, to] {
            qbit.nodes.entry((*chunk_name).clone()).or_insert(Node::new(0.3, 0));
        }
        let key = ((*from).clone(), (*to).clone());
        let entry = qbit.edges.entry(key).or_insert(0.0);
        *entry = (*entry + **w * 0.6).clamp(-3.0, 5.0);
        report.qumi_to_qbit_edges += 1;
        if taught_back.len() < 8 && !taught_back.contains(to) {
            taught_back.push((*to).clone());
        }
    }
    let mut transitions: Vec<_> = qumi
        .transitions
        .iter()
        .filter(|(_, w)| **w > 0.1)
        .collect();
    transitions.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
    for ((a, b, next), w) in transitions.iter().take(48) {
        for chunk_name in [a, b, next] {
            qbit.nodes.entry((*chunk_name).clone()).or_insert(Node::new(0.3, 0));
        }
        let key = ((*a).clone(), (*b).clone(), (*next).clone());
        let entry = qbit.transitions.entry(key).or_insert(0.0);
        *entry = (*entry + **w * 0.6).clamp(-3.0, 5.0);
        report.qumi_to_qbit_transitions += 1;
    }
    if !taught_back.is_empty() {
        qbit.learn_with_source(&taught_back, "qbit:qumi");
    }

    report.top_shared = taught_chunks;
    qstore.save(&qbit).map_err(|e| e.to_string())?;
    Ok(report)
}

/// Export a QBit as .neurons via the existing code path.
pub fn export_qbit(
    store: &Store,
    name: &str,
    dest: &std::path::Path,
    force: bool,
) -> Result<neurons::ExportReport, String> {
    let (qstore, _qbit) = load_qbit(store, name)?;
    neurons::export(&qstore, dest, force).map_err(|e| e.to_string())
}

/// Daemon/TUI tick for QBits: same autonomy principle — each QBit
/// decides sleep/dream/nudge for itself. Only when enabled; returns
/// one log line per QBit that acted (quiet QBits stay quiet).
pub fn tick_qbits(store: &Store, now: u64) -> Vec<String> {
    if !qbits_enabled(store) {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for name in list_qbits(store) {
        let qstore = qbit_store(store, &name);
        if let Ok(mut qbit) = qstore.load() {
            let outcome = crate::autonomy::tick(&mut qbit, Some(&qstore), now);
            let _ = qstore.save(&qbit);
            if outcome.decision.action != crate::brain::SelfAction::Quiet {
                lines.push(format!(
                    "QBit {name} decided {} — {}",
                    outcome.decision.action.name(),
                    outcome.detail
                ));
                if let Some(fragment) = outcome.nudge_fragment {
                    lines.push(format!("QBit {name}: {}", fragment.join(" ")));
                }
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::chunk as chunk_text;

    fn temp_store(tag: &str, qbits: bool) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("qumi-qbits-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.join("home"));
        store.setup().unwrap();
        if qbits {
            store.config_set("qbits_enabled", "true").unwrap();
        }
        (store, dir)
    }

    fn taught_qumi(store: &Store) -> Brain {
        let mut brain = store.load().unwrap();
        for _ in 0..5 {
            brain.learn(&chunk_text("apple is red"));
            brain.learn(&chunk_text("the cat sleeps"));
        }
        store.save(&brain).unwrap();
        brain
    }

    #[test]
    fn disabled_by_default_refuses_spawn_and_says_how() {
        let (store, dir) = temp_store("disabled", false);
        assert!(!qbits_enabled(&store));
        let qumi = taught_qumi(&store);
        let err = spawn(&store, &qumi, "pip", Some("apple")).unwrap_err();
        assert!(err.contains("qq setup --qbits"), "{err}");
        assert!(list_qbits(&store).is_empty());
        assert!(say(&store, "pip", "apple is").is_err());
        // Enabling in setup config allows it; disabling again leaves data.
        store.config_set("qbits_enabled", "true").unwrap();
        spawn(&store, &qumi, "pip", Some("apple")).unwrap();
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(say(&store, "pip", "apple is").is_err());
        assert!(
            qbit_dir(&store, "pip").join(".qumi").exists(),
            "disabling must not delete QBit data"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn spawn_from_topic_seeds_slice_and_learns_separately() {
        let (store, dir) = temp_store("spawn", true);
        let qumi = taught_qumi(&store);
        let report = spawn(&store, &qumi, "pip", Some("apple")).unwrap();
        assert!(report.contains("spawned QBit pip"), "{report}");
        assert_eq!(list_qbits(&store), vec!["pip".to_string()]);

        // Seeded from Qumi's apple slice: recalls red already.
        let reply = say(&store, "pip", "apple is").unwrap();
        assert_eq!(reply.first().map(|s| s.as_str()), Some("red"), "{reply:?}");

        // Learns separately: teach the QBit something Qumi doesn't know.
        for _ in 0..5 {
            say(&store, "pip", "moon is bright").unwrap();
        }
        let reply = say(&store, "pip", "moon is").unwrap();
        assert_eq!(reply.first().map(|s| s.as_str()), Some("bright"), "{reply:?}");
        let mut qumi_after = store.load().unwrap();
        assert_eq!(qumi_after.edge_weight("moon", "is"), 0.0, "no silent merging");
        let _ = qumi_after.generate(&chunk_text("moon is"), 4, |_| {});

        // Stats show superposition distribution.
        let stats = stats(&store, "pip").unwrap();
        assert!(stats.contains("superposition"), "{stats}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn blank_qbit_is_seed_only() {
        let (store, dir) = temp_store("blank", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "dot", None).unwrap();
        let (_qs, qbit) = load_qbit(&store, "dot").unwrap();
        assert_eq!(qbit.nodes.len(), SEED.len());
        assert!(qbit.edges.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn share_back_teaches_qumi_and_reports() {
        let (store, dir) = temp_store("share", true);
        let mut qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        for _ in 0..6 {
            say(&store, "pip", "moon is bright").unwrap();
        }
        assert_eq!(qumi.edge_weight("moon", "is"), 0.0);
        let report = share(&store, &mut qumi, "pip").unwrap();
        assert!(report.qbit_to_qumi_edges > 0, "{report:?}");
        assert!(report.qumi_to_qbit_edges > 0, "{report:?}");
        assert!(qumi.edge_weight("moon", "is") > 0.0);
        // Episode recorded with sibling source.
        assert!(
            qumi.episodes.iter().any(|e| e.source == "qbit:pip"),
            "share must be recorded, not silent"
        );
        store.save(&qumi).unwrap();
        let mut reborn = store.load().unwrap();
        let out = reborn.generate(&chunk_text("moon is"), 4, |_| {});
        assert_eq!(out.first().map(|s| s.as_str()), Some("bright"), "{out:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_stats_shows_own_memory_estimate_no_ranking() {
        let (store, dir) = temp_store("memstats", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", Some("apple")).unwrap();
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let out = stats(&store, "pip").unwrap();
        assert!(out.contains("memory est."), "{out}");
        assert!(out.contains("within the 32 MiB soft budget"), "{out}");
        assert!(out.contains("estimate, not measured"), "{out}");
        assert!(!out.to_lowercase().contains("rank"), "{out}");
        // Read-only: stats must not rewrite the sibling brain.
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_tiny_stats_own_line_read_only() {
        let (store, dir) = temp_store("tinystats", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        for _ in 0..3 {
            say(&store, "pip", "moon glow soft").unwrap();
        }
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let out = tiny_stats(&store, "pip").unwrap();
        assert_eq!(out.lines().count(), 1, "{out}");
        assert!(out.starts_with("pip chunks="), "{out}");
        assert!(!out.contains("moon"), "no chunk names: {out}");
        assert!(!out.to_lowercase().contains("rank"), "{out}");
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after, "reporting rewrote the sibling");
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0, "Qumi untouched");
        // Unknown sibling / disabled QBits refuse honestly, birth nobody.
        assert!(tiny_stats(&store, "nope").is_err());
        assert!(!qbit_dir(&store, "nope").exists());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(tiny_stats(&store, "pip").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }


    #[test]
    fn qbit_sequence_health_own_counts_read_only() {
        let (store, dir) = temp_store("seqhealth", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        // Blank sibling: honest none-yet under its own name.
        let out = sequence_health(&store, "pip").unwrap();
        assert!(out.contains("pip sequence health: no sequence steps yet"), "{out}");
        for _ in 0..3 {
            say(&store, "pip", "moon glow soft").unwrap();
        }
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let out = sequence_health(&store, "pip").unwrap();
        assert!(out.contains("pip sequence health:"), "{out}");
        assert!(out.contains("step(s)"), "{out}");
        assert!(!out.contains("moon"), "no chunk names: {out}");
        assert!(!out.to_lowercase().contains("rank"), "{out}");
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after, "reporting rewrote the sibling");
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0, "Qumi untouched");
        // Unknown sibling / disabled QBits refuse honestly, birth nobody.
        assert!(sequence_health(&store, "nope").is_err());
        assert!(!qbit_dir(&store, "nope").exists());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(sequence_health(&store, "pip").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_link_health_own_counts_read_only() {
        let (store, dir) = temp_store("linkhealth", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        let out = link_health(&store, "pip").unwrap();
        assert!(out.contains("pip link health: no association links yet"), "{out}");
        for _ in 0..3 {
            say(&store, "pip", "moon glow soft").unwrap();
        }
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let out = link_health(&store, "pip").unwrap();
        assert!(out.contains("pip link health:"), "{out}");
        assert!(out.contains("link(s)"), "{out}");
        assert!(!out.contains("moon"), "no chunk names: {out}");
        assert!(!out.to_lowercase().contains("rank"), "{out}");
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after, "reporting rewrote the sibling");
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0, "Qumi untouched");
        assert!(link_health(&store, "nope").is_err());
        assert!(!qbit_dir(&store, "nope").exists());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(link_health(&store, "pip").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_tug_of_war_uses_own_links_read_only() {
        let (store, dir) = temp_store("tug", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        // Blank sibling: honest none-yet, no invented round.
        let ask = play_tug_of_war(&store, "pip", None).unwrap();
        assert!(ask.contains("none yet"), "{ask}");
        assert!(ask.contains("no ranking"), "{ask}");
        // Teach only the sibling; its round comes from its own links.
        for _ in 0..6 {
            say(&store, "pip", "moon glow soft").unwrap();
            say(&store, "pip", "moon glow bright").unwrap();
        }
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let ask = play_tug_of_war(&store, "pip", None).unwrap();
        assert!(ask.contains("chunk she knows:"), "{ask}");
        assert!(
            ask.contains("guess: qq qbit play pip tug-of-war <chunk>"),
            "hint must point at the sibling command: {ask}"
        );
        assert!(!ask.contains("guess: qq play tug-of-war"), "{ask}");
        let reveal = play_tug_of_war(&store, "pip", Some("glow")).unwrap();
        assert!(reveal.contains("answer:"), "{reveal}");
        assert!(reveal.contains("guessing taught and changed nothing"), "{reveal}");
        // Read-only: sibling brain byte-identical, Qumi untouched.
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after);
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0);
        // Unknown sibling / disabled QBits refuse honestly.
        assert!(play_tug_of_war(&store, "nope", None).is_err());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(play_tug_of_war(&store, "pip", None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_next_word_uses_own_sequences_read_only() {
        let (store, dir) = temp_store("nextword", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        // Blank sibling: honest none-yet, no invented round.
        let ask = play_next_word(&store, "pip", None).unwrap();
        assert!(ask.contains("none yet"), "{ask}");
        assert!(ask.contains("no ranking"), "{ask}");
        // Teach only the sibling: glow -> soft strong, glow -> bright weak.
        for _ in 0..6 {
            say(&store, "pip", "moon glow soft").unwrap();
        }
        say(&store, "pip", "moon glow bright").unwrap();
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let ask = play_next_word(&store, "pip", None).unwrap();
        assert!(ask.contains("one chunk she knows: glow"), "{ask}");
        assert!(!ask.contains("soft"), "ask must not leak the answer: {ask}");
        assert!(
            ask.contains("guess: qq qbit play pip next-word <chunk>"),
            "hint must point at the sibling command: {ask}"
        );
        assert!(!ask.contains("guess: qq play next-word"), "{ask}");
        let reveal = play_next_word(&store, "pip", Some("soft")).unwrap();
        assert!(reveal.contains("answer: soft follows glow most strongly"), "{reveal}");
        assert!(reveal.contains("guessing taught and changed nothing"), "{reveal}");
        // Read-only: sibling brain byte-identical, Qumi untouched.
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after);
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0);
        // Unknown sibling / disabled QBits refuse honestly, birth nobody.
        assert!(play_next_word(&store, "nope", None).is_err());
        assert!(!qbit_dir(&store, "nope").exists());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(play_next_word(&store, "pip", None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_prev_or_next_uses_own_sequences_read_only() {
        let (store, dir) = temp_store("prevnext", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        // Blank sibling: honest none-yet, no invented round.
        let ask = play_prev_or_next(&store, "pip", None).unwrap();
        assert!(ask.contains("none yet"), "{ask}");
        assert!(ask.contains("no ranking"), "{ask}");
        // Teach only the sibling one sequence direction: glow -> soft.
        for _ in 0..6 {
            say(&store, "pip", "moon glow soft").unwrap();
        }
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let ask = play_prev_or_next(&store, "pip", None).unwrap();
        assert!(ask.contains("two chunks she knows: glow / soft"), "{ask}");
        assert!(
            ask.contains("guess: qq qbit play pip prev-or-next glow"),
            "hint must point at the sibling command: {ask}"
        );
        assert!(!ask.contains("guess: qq play prev-or-next"), "{ask}");
        let reveal = play_prev_or_next(&store, "pip", Some("glow")).unwrap();
        assert!(reveal.contains("answer: glow comes first"), "{reveal}");
        assert!(reveal.contains("guessing taught and changed nothing"), "{reveal}");
        // Read-only: sibling brain byte-identical, Qumi untouched.
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after);
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0);
        // Unknown sibling / disabled QBits refuse honestly, birth nobody.
        assert!(play_prev_or_next(&store, "nope", None).is_err());
        assert!(!qbit_dir(&store, "nope").exists());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(play_prev_or_next(&store, "pip", None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_check_links_own_counts_read_only() {
        let (store, dir) = temp_store("checklinks", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        for _ in 0..3 {
            say(&store, "pip", "moon glow soft").unwrap();
        }
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let out = check_links(&store, "pip").unwrap();
        assert!(out.contains("QBit pip link check"), "{out}");
        assert!(out.contains("no ranking"), "{out}");
        assert!(out.contains("chunks (memories, seeds left out): 3"), "{out}");
        assert!(out.contains("links look tidy"), "{out}");
        assert!(out.contains("nothing repaired or pruned"), "{out}");
        // Read-only: sibling brain byte-identical, Qumi untouched.
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after);
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0);
        // Unknown sibling / disabled QBits refuse honestly.
        assert!(check_links(&store, "nope").is_err());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(check_links(&store, "pip").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_rhythm_own_days_read_only() {
        let (store, dir) = temp_store("rhythm", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        // Blank sibling: honest none-yet, not Qumi's days dressed up.
        let blank = rhythm(&store, "pip", 14).unwrap();
        assert!(blank.contains("QBit pip rhythm"), "{blank}");
        assert!(blank.contains("no ranking"), "{blank}");
        assert!(blank.contains("rhythm=(none yet"), "{blank}");
        for _ in 0..3 {
            say(&store, "pip", "moon glow soft").unwrap();
        }
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let out = rhythm(&store, "pip", 14).unwrap();
        assert!(out.contains("episodes=3"), "{out}");
        assert!(out.contains("no streaks, no guilt"), "{out}");
        assert!(!out.contains("apple"), "Qumi's chunks stay out: {out}");
        // Read-only: sibling file byte-identical, Qumi untouched.
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after);
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0);
        // Unknown sibling / disabled QBits refuse honestly.
        assert!(rhythm(&store, "nope", 14).is_err());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(rhythm(&store, "pip", 14).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_hubs_own_chunks_read_only() {
        let (store, dir) = temp_store("hubs", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", None).unwrap();
        let blank = hubs(&store, "pip", 12).unwrap();
        assert!(blank.contains("QBit pip hub chunks"), "{blank}");
        assert!(blank.contains("no ranking"), "{blank}");
        assert!(blank.contains("none yet"), "{blank}");
        for _ in 0..3 {
            say(&store, "pip", "moon glow soft").unwrap();
        }
        let before = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        let out = hubs(&store, "pip", 2).unwrap();
        assert!(out.contains("moon"), "{out}");
        assert!(out.contains("neighbors"), "{out}");
        assert!(!out.contains("apple"), "Qumi's chunks stay out: {out}");
        assert_eq!(out.lines().filter(|l| l.contains("neighbors")).count(), 2, "{out}");
        let after = std::fs::read(qbit_dir(&store, "pip").join(".qumi")).unwrap();
        assert_eq!(before, after);
        assert_eq!(store.load().unwrap().edge_weight("moon", "glow"), 0.0);
        assert!(hubs(&store, "nope", 12).is_err());
        store.config_set("qbits_enabled", "false").unwrap();
        assert!(hubs(&store, "pip", 12).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn qbit_exportable_as_neurons() {
        let (store, dir) = temp_store("export", true);
        let qumi = taught_qumi(&store);
        spawn(&store, &qumi, "pip", Some("apple")).unwrap();
        let dest = dir.join("pip.neurons");
        let report = export_qbit(&store, "pip", &dest, false).unwrap();
        assert!(report.bytes > 0);
        assert!(dest.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

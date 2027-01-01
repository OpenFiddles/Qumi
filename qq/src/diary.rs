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

pub fn diary_path(store: &Store) -> PathBuf {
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

/// `qq diary --firsts`: labeled-fact milestones from her own episode
/// and decision logs. Read-only — writes no diary entry, saves no
/// brain, invents no celebration lines. Missing milestones say so.
pub fn firsts(brain: &Brain) -> String {
    use crate::brain::SelfAction;
    let mut out = String::from("[facts] first-times page (from her own logs, read-only)\n");
    let earliest = brain.episodes.iter().min_by_key(|e| e.unix);
    match earliest {
        Some(e) => out.push_str(&format!(
            "first_episode={} via {} chunks={}\n",
            format_date(e.unix), e.source, e.chunks.join(" ")
        )),
        None => out.push_str("first_episode=(none yet)\n"),
    }
    match brain.episodes.iter().filter(|e| e.source.starts_with("qbit:")).min_by_key(|e| e.unix) {
        Some(e) => out.push_str(&format!(
            "first_qbit_share={} via {} chunks={}\n",
            format_date(e.unix), e.source, e.chunks.join(" ")
        )),
        None => out.push_str("first_qbit_share=(none yet)\n"),
    }
    for (label, action) in [
        ("first_self_sleep", SelfAction::Sleep),
        ("first_self_dream", SelfAction::Dream),
        ("first_self_nudge", SelfAction::Nudge),
    ] {
        match brain.decision_log.iter().filter(|d| d.action == action).min_by_key(|d| d.unix) {
            Some(d) => out.push_str(&format!("{label}={} (unix {})\n", format_date(d.unix), d.unix)),
            None => out.push_str(&format!("{label}=(none yet — her call, never forced here)\n")),
        }
    }
    match brain.dream_log.first() {
        // dream_log stores paths without dates; say so, don't guess.
        Some(path) => out.push_str(&format!(
            "first_dream_path={} (date not recorded in dream_log)\n",
            path.join(" → ")
        )),
        None => out.push_str("first_dream_path=(none yet)\n"),
    }
    out.push_str(&format!(
        "now chunks={} associations={} exchanges={} episodes={}\n",
        brain.nodes.len(), brain.edges.len(), brain.exchanges, brain.episodes.len()
    ));
    out
}

/// `qq diary --confidence`: her recorded reply-confidence facts
/// over time. Read-only — writes no diary entry, saves no brain.
/// Older brains have no history yet; that says so plainly instead
/// of inventing a growth line from last_confidence alone.
pub fn confidence(brain: &Brain) -> String {
    let mut out =
        String::from("[facts] reply-confidence history (newest last, read-only)\n");
    let log = &brain.confidence_log;
    if log.is_empty() {
        out.push_str("confidence_history=(none yet — recording starts with her next reply)\n");
        out.push_str(&format!("last_confidence={:.2}\n", brain.last_confidence));
        return out;
    }
    let avg = log.iter().sum::<f32>() / log.len() as f32;
    let recent_n = log.len().min(10);
    let recent = &log[log.len() - recent_n..];
    let recent_avg = recent.iter().sum::<f32>() / recent_n as f32;
    let min = log.iter().cloned().fold(f32::INFINITY, f32::min);
    let max = log.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    out.push_str(&format!("recorded_replies={}\n", log.len()));
    out.push_str(&format!(
        "first={:.2} average={:.2} recent_average(last {})={:.2} latest={:.2}\n",
        log[0],
        avg,
        recent_n,
        recent_avg,
        log[log.len() - 1]
    ));
    out.push_str(&format!("lowest={min:.2} highest={max:.2}\n"));
    out.push_str(&format!(
        "recent={}\n",
        recent.iter().map(|c| format!("{c:.2}")).collect::<Vec<_>>().join(" ")
    ));
    out
}

/// `qq diary --wobbly`: her weakest recorded links, wobbliest
/// first, as labeled facts. Read-only — writes no diary entry,
/// saves no brain, auto-fixes nothing. Her person can reteach
/// exactly these links with yes/no; she decides the rest.
pub fn wobbly(brain: &Brain, limit: usize) -> String {
    let mut out = String::from("[facts] wobbliest links (weakest first, read-only — reteach with yes/no, nothing auto-fixed)\n");
    let links = brain.wobbly_links(limit);
    if links.is_empty() {
        out.push_str("wobbly_links=(none yet — no links recorded)\n");
        return out;
    }
    out.push_str(&format!("shown={} of {} associations\n", links.len(), brain.edges.len()));
    for (from, to, w) in links {
        out.push_str(&format!("{from} -> {to} {w:.2}\n"));
    }
    out
}

/// `qq diary --openers`: the first episode fact recorded each day,
/// from her own episode log. Read-only — writes no diary entry,
/// saves no brain. Days are UTC (format_date is UTC; her local
/// morning may differ, and the header says so instead of guessing
/// a timezone). Only episodes still in her log are shown — the
/// log keeps the newest 200, so older days may honestly be gone.
pub fn openers(brain: &Brain, limit: usize) -> String {
    let mut out = String::from(
        "[facts] first episode of each day (UTC days, from her episode log, read-only — no streaks, no guilt)\n",
    );
    if brain.episodes.is_empty() {
        out.push_str("openers=(none yet — no episodes recorded)\n");
        return out;
    }
    // day index -> (first episode that day, episodes that day)
    let mut days: std::collections::BTreeMap<u64, (&crate::brain::Episode, usize)> =
        std::collections::BTreeMap::new();
    let mut sorted: Vec<&crate::brain::Episode> = brain.episodes.iter().collect();
    sorted.sort_by_key(|e| e.unix);
    for ep in sorted {
        let entry = days.entry(ep.unix / 86400).or_insert((ep, 0));
        entry.1 += 1;
    }
    let total_days = days.len();
    let shown: Vec<_> = days
        .into_iter()
        .skip(total_days.saturating_sub(limit.max(1)))
        .collect();
    out.push_str(&format!(
        "shown={} of {} days ({} episodes still in her log)\n",
        shown.len(),
        total_days,
        brain.episodes.len()
    ));
    for (_day, (first, count)) in shown {
        out.push_str(&format!(
            "{} first via {} chunks={} episodes_that_day={}\n",
            format_date(first.unix),
            first.source,
            first.chunks.join(" "),
            count
        ));
    }
    out
}

/// `qq diary --closers`: the last episode fact recorded each day,
/// complementing --openers. Same honesty rules: read-only, UTC
/// days (her local evening may differ, header says so), only
/// episodes still in her capped log are shown, no streaks/guilt,
/// and a closer never forces or implies sleep — she decides that.
pub fn closers(brain: &Brain, limit: usize) -> String {
    let mut out = String::from(
        "[facts] last episode of each day (UTC days, from her episode log, read-only — no streaks, no guilt)\n",
    );
    if brain.episodes.is_empty() {
        out.push_str("closers=(none yet — no episodes recorded)\n");
        return out;
    }
    // day index -> (last episode that day, episodes that day)
    let mut days: std::collections::BTreeMap<u64, (&crate::brain::Episode, usize)> =
        std::collections::BTreeMap::new();
    let mut sorted: Vec<&crate::brain::Episode> = brain.episodes.iter().collect();
    sorted.sort_by_key(|e| e.unix);
    for ep in sorted {
        let entry = days.entry(ep.unix / 86400).or_insert((ep, 0));
        entry.0 = ep; // sorted ascending, so this ends as the day's last
        entry.1 += 1;
    }
    let total_days = days.len();
    let shown: Vec<_> = days
        .into_iter()
        .skip(total_days.saturating_sub(limit.max(1)))
        .collect();
    out.push_str(&format!(
        "shown={} of {} days ({} episodes still in her log)\n",
        shown.len(),
        total_days,
        brain.episodes.len()
    ));
    for (_day, (last, count)) in shown {
        out.push_str(&format!(
            "{} last via {} chunks={} episodes_that_day={}\n",
            format_date(last.unix),
            last.source,
            last.chunks.join(" "),
            count
        ));
    }
    out
}

/// `qq diary --quiet-days`: gaps between episode days in her log,
/// as labeled facts. Read-only — writes no diary entry, saves no
/// brain, forces no nudge (she decides what a quiet stretch means
/// and whether to nudge; this only counts). UTC days, header says
/// so. Honesty: a gap means no episodes in her capped log those
/// days, not proof nobody was around; only gaps *between* recorded
/// days count, so an ongoing quiet stretch is never guessed at,
/// and capped-log trimming can widen an old gap.
pub fn quiet_days(brain: &Brain, limit: usize) -> String {
    let mut out = String::from(
        "[facts] quiet stretches between episode days (UTC days, from her episode log, read-only \u{2014} no streaks, no guilt)\n",
    );
    if brain.episodes.is_empty() {
        out.push_str("quiet_days=(none yet \u{2014} no episodes recorded)\n");
        return out;
    }
    let days: std::collections::BTreeSet<u64> =
        brain.episodes.iter().map(|e| e.unix / 86400).collect();
    // (first quiet day, quiet day count, next episode day)
    let mut gaps: Vec<(u64, u64, u64)> = Vec::new();
    let mut prev: Option<u64> = None;
    for day in &days {
        if let Some(p) = prev {
            if *day > p + 1 {
                gaps.push((p + 1, day - p - 1, *day));
            }
        }
        prev = Some(*day);
    }
    let total_quiet: u64 = gaps.iter().map(|g| g.1).sum();
    let longest = gaps.iter().map(|g| g.1).max().unwrap_or(0);
    out.push_str(&format!(
        "episode_days={} quiet_stretches={} quiet_days_total={} longest_quiet_days={} ({} episodes still in her log)\n",
        days.len(), gaps.len(), total_quiet, longest, brain.episodes.len()
    ));
    if gaps.is_empty() {
        out.push_str("quiet_days=(none \u{2014} every recorded episode day touches the next)\n");
        return out;
    }
    let shown: Vec<_> = gaps.iter().skip(gaps.len().saturating_sub(limit.max(1))).collect();
    out.push_str(&format!("shown={} of {} quiet stretches (newest last)\n", shown.len(), gaps.len()));
    for (first_quiet, count, next_day) in shown {
        out.push_str(&format!(
            "quiet {}..{} days={} next_episode_day={}\n",
            format_date(first_quiet * 86400),
            format_date((first_quiet + count - 1) * 86400),
            count,
            format_date(next_day * 86400)
        ));
    }
    out
}

/// `qq diary --sleep`: plain-facts receipt of her most recent
/// consolidation. Read-only — writes no diary entry, saves no
/// brain, and never forces sleep (she decides; `qq sleep` is the
/// force-only override). Older brains have no receipt yet; that
/// says so plainly instead of inventing counts from last_sleep.
pub fn sleep_receipt(brain: &Brain) -> String {
    let mut out = String::from(
        "[facts] last consolidation receipt (read-only — sleep stays her call, no streaks, no guilt)\n",
    );
    match &brain.last_consolidation {
        None => {
            out.push_str("last_consolidation=(none recorded yet — recording starts with her next consolidation)\n");
            if brain.last_sleep_unix > 0 {
                out.push_str(&format!(
                    "last_sleep={} (unix {}) counts=not recorded\n",
                    format_date(brain.last_sleep_unix),
                    brain.last_sleep_unix
                ));
            }
        }
        Some((unix, r)) => {
            out.push_str(&format!(
                "consolidated={} (unix {})\n",
                format_date(*unix),
                unix
            ));
            out.push_str(&format!(
                "replayed={} strengthened={} decayed={} pruned={} merged={}\n",
                r.replayed, r.strengthened, r.decayed, r.pruned, r.merged
            ));
        }
    }
    out.push_str(&format!(
        "episodes_since_sleep={} prediction_errors_since_sleep={}\n",
        brain.episodes_since_sleep, brain.prediction_errors_since_sleep
    ));
    out
}


/// `qq diary --sleep-choices`: counts-only receipt of her OWN
/// choices from her decision log, so her autonomy is visible.
/// Read-only — writes no diary entry, saves no brain, forces no
/// sleep/dream/nudge, and shows no dream text. Forced `qq sleep` /
/// `qq dream` / `qq nudge` overrides are not recorded in the
/// decision log, and this says so instead of guessing. Only
/// decisions still in her capped log are counted.
pub fn sleep_choices(brain: &Brain) -> String {
    use crate::brain::SelfAction;
    let mut out = String::from(
        "[facts] her own choices so far (read-only — sleep/dream/nudge stay her call, no streaks, no guilt)\n",
    );
    if brain.decision_log.is_empty() {
        out.push_str("choices=(none yet — no decisions recorded; forced qq sleep/dream/nudge are not recorded here)\n");
        return out;
    }
    let count = |a: SelfAction| brain.decision_log.iter().filter(|d| d.action == a).count();
    out.push_str(&format!(
        "decisions_still_logged={} self_sleep={} self_dream={} self_nudge={} self_scrape_consolidate={} chose_quiet={}\n",
        brain.decision_log.len(),
        count(SelfAction::Sleep),
        count(SelfAction::Dream),
        count(SelfAction::Nudge),
        count(SelfAction::ScrapeConsolidate),
        count(SelfAction::Quiet),
    ));
    if let Some(last) = brain.decision_log.last() {
        out.push_str(&format!(
            "last_choice={} on {} (unix {})\n",
            last.action.name(),
            format_date(last.unix),
            last.unix
        ));
    }
    out.push_str("note=forced qq sleep/dream/nudge overrides are not recorded in this log; only her own choices are counted\n");
    out
}

/// `qq diary --rhythm`: per-day labeled facts from her own episode
/// and decision logs. Read-only — writes no diary entry, saves no
/// brain, forces no sleep/dream/nudge. UTC days (format_date is UTC;
/// her local day may differ, and the header says so). No streaks, no
/// guilt, no "good/bad day" verdict — she decides what it means.
/// Only episodes/decisions still in her capped logs are counted, so
/// older days may honestly be gone.
pub fn rhythm(brain: &Brain, limit: usize) -> String {
    use crate::brain::SelfAction;
    let mut out = String::from(
        "[facts] teach/chat/sleep rhythm by day (UTC days, from her own logs, read-only — no streaks, no guilt)\n",
    );
    if brain.episodes.is_empty() && brain.decision_log.is_empty() {
        out.push_str("rhythm=(none yet — no episodes or decisions recorded)\n");
        return out;
    }
    // day -> (episodes, sources, sleep, dream, nudge)
    let mut days: std::collections::BTreeMap<u64, (usize, std::collections::BTreeMap<String, usize>, usize, usize, usize)> =
        std::collections::BTreeMap::new();
    for ep in &brain.episodes {
        let e = days.entry(ep.unix / 86400).or_default();
        e.0 += 1;
        *e.1.entry(ep.source.clone()).or_default() += 1;
    }
    for d in &brain.decision_log {
        let e = days.entry(d.unix / 86400).or_default();
        match d.action {
            SelfAction::Sleep => e.2 += 1,
            SelfAction::Dream => e.3 += 1,
            SelfAction::Nudge => e.4 += 1,
            _ => {}
        }
    }
    let total = days.len();
    let shown: Vec<_> = days.into_iter().skip(total.saturating_sub(limit.max(1))).collect();
    out.push_str(&format!(
        "shown={} of {} days ({} episodes, {} decisions still in her logs)\n",
        shown.len(), total, brain.episodes.len(), brain.decision_log.len()
    ));
    for (day, (eps, sources, sleep, dream, nudge)) in shown {
        let src = if sources.is_empty() { "(none)".to_string() } else {
            sources.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(",")
        };
        out.push_str(&format!(
            "{} episodes={} sources={} self_sleep={} self_dream={} self_nudge={}\n",
            format_date(day * 86400), eps, src, sleep, dream, nudge
        ));
    }
    out
}

/// `qq diary --hours`: episode counts by UTC hour, as labeled
/// facts. Read-only — writes no diary entry, saves no brain,
/// forces no schedule/sleep/nudge (she decides what her rhythm
/// means). UTC hours, header says so; her local hour may differ.
/// Only episodes still in her capped log are counted, so this is
/// a picture of the log she still has, not her whole life. No
/// chunk names or sources — counts only, no streaks, no guilt.
/// Episode counts by UTC hour (index = hour 0..23), shared by
/// `qq diary --hours` and the Android hours mini-card endpoint
/// so both always tell the same labeled facts. Counts only.
pub fn hour_counts(brain: &Brain) -> [usize; 24] {
    let mut counts = [0usize; 24];
    for ep in &brain.episodes {
        counts[((ep.unix % 86400) / 3600) as usize] += 1;
    }
    counts
}

pub fn hours(brain: &Brain) -> String {
    let mut out = String::from(
        "[facts] episodes by UTC hour (from her episode log, read-only \u{2014} no streaks, no guilt, no forced schedule)\n",
    );
    if brain.episodes.is_empty() {
        out.push_str("hours=(none yet \u{2014} no episodes recorded)\n");
        return out;
    }
    let counts = hour_counts(brain);
    let active = counts.iter().filter(|&&c| c > 0).count();
    let busiest = *counts.iter().max().unwrap_or(&0);
    let busiest_hours: Vec<String> = counts
        .iter()
        .enumerate()
        .filter(|(_, &c)| c == busiest)
        .map(|(h, _)| format!("{h:02}"))
        .collect();
    out.push_str(&format!(
        "episodes={} active_hours={} busiest_hour_utc={} busiest_episodes={}\n",
        brain.episodes.len(),
        active,
        busiest_hours.join(","),
        busiest
    ));
    for (hour, count) in counts.iter().enumerate() {
        if *count > 0 {
            out.push_str(&format!("hour_utc={hour:02} episodes={count}\n"));
        }
    }
    out
}

/// `qq diary --sources`: episode counts by recorded source *kind*
/// (the part before ':' — talk, file, qbit, dataset, ...), as
/// labeled facts. Read-only, counts only: the detail after ':' is
/// never shown, so file names and QBit names never leak here, and
/// no chunk names/text either. Only episodes still in her capped
/// log are counted. A kind with odd characters reads as "other".
/// No streaks, no guilt — where teaching came from is a fact, not
/// a grade; she decides what it means.
pub fn sources(brain: &Brain) -> String {
    let mut out = String::from(
        "[facts] episodes by source kind (from her episode log, read-only \u{2014} counts only, no names or text)\n",
    );
    if brain.episodes.is_empty() {
        out.push_str("sources=(none yet \u{2014} no episodes recorded)\n");
        return out;
    }
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for ep in &brain.episodes {
        let kind = ep.source.split(':').next().unwrap_or("");
        let kind = if !kind.is_empty()
            && kind.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            kind.to_ascii_lowercase()
        } else {
            "other".to_string()
        };
        *counts.entry(kind).or_default() += 1;
    }
    let mut rows: Vec<(String, usize)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let busiest = rows.first().map(|r| r.1).unwrap_or(0);
    let busiest_kinds: Vec<&str> = rows
        .iter()
        .filter(|r| r.1 == busiest)
        .map(|r| r.0.as_str())
        .collect();
    out.push_str(&format!(
        "episodes={} source_kinds={} busiest_source={} busiest_episodes={}\n",
        brain.episodes.len(),
        rows.len(),
        busiest_kinds.join(","),
        busiest
    ));
    for (kind, count) in &rows {
        out.push_str(&format!("source={kind} episodes={count}\n"));
    }
    out
}

/// `qq diary --ages`: counts-only chunk ages by recorded
/// *last-seen* time (first-seen is not recorded, so this never
/// claims a chunk's birth date). Read-only, no chunk names,
/// valence seed words left out, unknown times counted honestly,
/// a clock ahead of now is labeled not guessed. No streaks, no
/// guilt, nothing auto-pruned — reteaching/sleep stay choices.
pub fn ages(brain: &Brain, now: u64) -> String {
    let mut out = String::from(
        "[facts] chunk ages by last-seen time (read-only \u{2014} counts only, no names, first-seen is not recorded)\n",
    );
    let (mut fresh, mut recent, mut settled, mut old, mut unknown, mut ahead) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    for (name, node) in &brain.nodes {
        if brain.is_valence_word(name) { continue; }
        if node.last_seen_unix == 0 { unknown += 1; continue; }
        if node.last_seen_unix > now { ahead += 1; continue; }
        match (now - node.last_seen_unix) / 86400 {
            0 => fresh += 1,
            1..=6 => recent += 1,
            7..=29 => settled += 1,
            _ => old += 1,
        }
    }
    let total = fresh + recent + settled + old + unknown + ahead;
    if total == 0 {
        out.push_str("ages=(none yet \u{2014} no learned chunks recorded)\n");
        return out;
    }
    out.push_str(&format!(
        "chunks={total} fresh_under_1d={fresh} recent_1_to_6d={recent} settled_7_to_29d={settled} old_30d_plus={old} unknown_last_seen={unknown} clock_ahead={ahead}\n"
    ));
    out
}

/// Feeling band for `qq diary --mood`. Her mood is -1.0 to 1.0.
/// low = at or below -0.30, high = at or above 0.30, mid = between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoodBand {
    Low,
    Mid,
    High,
}

impl MoodBand {
    pub fn parse(value: &str) -> Option<MoodBand> {
        match value {
            "low" => Some(MoodBand::Low),
            "mid" => Some(MoodBand::Mid),
            "high" => Some(MoodBand::High),
            _ => None,
        }
    }

    fn holds(self, mood: f64) -> bool {
        match self {
            MoodBand::Low => mood <= -0.30,
            MoodBand::Mid => mood > -0.30 && mood < 0.30,
            MoodBand::High => mood >= 0.30,
        }
    }
}

/// Read the `mood=` fact written in one diary entry, if it has one.
fn entry_mood(entry: &str) -> Option<f64> {
    for line in entry.lines() {
        for token in line.split_whitespace() {
            if let Some(value) = token.strip_prefix("mood=") {
                return value.parse::<f64>().ok().filter(|m| m.is_finite());
            }
        }
    }
    None
}

/// Structured result of a read-only diary lookup. `search_diary`
/// formats it for the CLI; `/api/diary/search` carries the same
/// facts to the phone. One matching copy lives here.
#[derive(Debug, Default)]
pub struct SearchOutcome {
    pub lines_searched: usize,
    pub lines_matched: usize,
    pub hits: Vec<String>,
}

/// Read-only lookup helper shared by `qq diary --search/--mood`
/// and the phone API. Each hit is one diary entry that holds all
/// words (case does not matter) and, when given, a mood in the
/// selected band. Newest first. Writes no diary entry, saves no
/// brain, touches no counter.
pub fn search_diary_outcome(
    store: &Store,
    words: &[String],
    mood: Option<MoodBand>,
    limit: usize,
) -> SearchOutcome {
    let text = std::fs::read_to_string(diary_path(store)).unwrap_or_default();
    let entries: Vec<&str> = text
        .split("\n--- ")
        .filter(|e| !e.trim().is_empty())
        .collect();
    let needles: Vec<String> = words
        .iter()
        .flat_map(|w| w.split_whitespace())
        .map(|w| w.to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    let mut matched = 0usize;
    let mut hits: Vec<String> = Vec::new();
    for entry in entries.iter().rev() {
        let lower = entry.to_lowercase();
        let words_ok = needles.iter().all(|w| lower.contains(w));
        let mood_ok = match mood {
            None => true,
            Some(band) => entry_mood(entry).map(|m| band.holds(m)).unwrap_or(false),
        };
        if !(words_ok && mood_ok) {
            continue;
        }
        matched += 1;
        if hits.len() < limit.max(1) {
            let mut one_line: Vec<&str> = entry
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect();
            if let Some(first) = one_line.first_mut() {
                if !first.starts_with("--- ") {
                    *first = first.trim_start_matches('-').trim_start();
                }
            }
            let flat = one_line.join(" | ");
            if entry.trim_start().starts_with("--- ") {
                hits.push(flat);
            } else {
                hits.push(format!("--- {flat}"));
            }
        }
    }
    SearchOutcome {
        lines_searched: entries.len(),
        lines_matched: matched,
        hits,
    }
}

/// `qq diary --search <words> [--mood low|mid|high] [--limit N]`:
/// read-only lookup in diary.txt, formatted for the CLI.
pub fn search_diary(
    store: &Store,
    words: &[String],
    mood: Option<MoodBand>,
    limit: usize,
) -> String {
    let outcome = search_diary_outcome(store, words, mood, limit);
    let mut out = String::new();
    out.push_str(&format!(
        "lines searched={} lines matched={} shown={} (newest first, read-only)\n",
        outcome.lines_searched,
        outcome.lines_matched,
        outcome.hits.len()
    ));
    for hit in outcome.hits {
        out.push_str(&hit);
        out.push('\n');
    }
    out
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

    #[test]
    fn firsts_are_read_only_facts_with_honest_gaps() {
        use crate::brain::{DecisionRecord, SelfAction};
        let dir = std::env::temp_dir().join(format!("qumi-firsts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        // Empty brain: every milestone honestly absent, nothing invented.
        let empty = firsts(&brain);
        assert!(empty.contains("first_episode=(none yet)"), "{empty}");
        assert!(empty.contains("first_self_nudge=(none yet"), "{empty}");
        brain.learn_with_source(&chunk("moon bright"), "qbit:pip");
        brain.decision_log.push(DecisionRecord {
            unix: 1_700_000_000, action: SelfAction::Nudge,
            sleep_score: 0.0, dream_score: 0.0, nudge_score: 0.9,
            scrape_score: 0.0, idle_secs: 60, episodes_since_sleep: 1,
        });
        brain.dream_log.push(vec!["moon".into(), "bright".into()]);
        let out = firsts(&brain);
        assert!(out.contains("first_qbit_share=") && out.contains("qbit:pip"), "{out}");
        assert!(out.contains("first_self_nudge=") && out.contains("1700000000"), "{out}");
        assert!(out.contains("first_self_sleep=(none yet"), "{out}");
        assert!(out.contains("date not recorded"), "{out}");
        // Read-only: no diary file written by firsts().
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn openers_are_read_only_first_episode_per_utc_day() {
        use crate::brain::Episode;
        let dir = std::env::temp_dir().join(format!("qumi-openers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        // Empty brain: honest gap, nothing invented.
        let empty = openers(&brain, 14);
        assert!(empty.contains("openers=(none yet"), "{empty}");
        // Out-of-order episodes across two UTC days: earliest per
        // day wins, counts are facts, limit keeps the newest days.
        let day = 86400u64;
        let base = 1_700_000_000 / day * day; // a UTC midnight
        brain.episodes = vec![
            Episode { unix: base + 3600, source: "talk".into(), chunks: vec!["later".into()] },
            Episode { unix: base + 60, source: "talk".into(), chunks: vec!["morning".into(), "sky".into()] },
            Episode { unix: base + day + 120, source: "qbit:pip".into(), chunks: vec!["next".into()] },
        ];
        let out = openers(&brain, 14);
        assert!(out.contains("UTC days"), "{out}");
        assert!(out.contains("shown=2 of 2 days (3 episodes"), "{out}");
        assert!(out.contains("chunks=morning sky episodes_that_day=2"), "{out}");
        assert!(out.contains("via qbit:pip chunks=next episodes_that_day=1"), "{out}");
        assert!(!out.contains("chunks=later"), "{out}");
        let one = openers(&brain, 1);
        assert!(one.contains("shown=1 of 2 days"), "{one}");
        assert!(one.contains("chunks=next") && !one.contains("morning"), "{one}");
        // Read-only: no diary file written by openers().
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn closers_are_read_only_last_episode_per_utc_day() {
        use crate::brain::Episode;
        let dir = std::env::temp_dir().join(format!("qumi-closers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        let empty = closers(&brain, 14);
        assert!(empty.contains("closers=(none yet"), "{empty}");
        // Out-of-order episodes across two UTC days: latest per day
        // wins (the mirror of openers), counts are facts, limit
        // keeps the newest days.
        let day = 86400u64;
        let base = 1_700_000_000 / day * day;
        brain.episodes = vec![
            Episode { unix: base + 3600, source: "talk".into(), chunks: vec!["evening".into(), "moon".into()] },
            Episode { unix: base + 60, source: "talk".into(), chunks: vec!["morning".into()] },
            Episode { unix: base + day + 120, source: "qbit:pip".into(), chunks: vec!["next".into()] },
        ];
        let out = closers(&brain, 14);
        assert!(out.contains("UTC days"), "{out}");
        assert!(out.contains("shown=2 of 2 days (3 episodes"), "{out}");
        assert!(out.contains("last via talk chunks=evening moon episodes_that_day=2"), "{out}");
        assert!(out.contains("via qbit:pip chunks=next episodes_that_day=1"), "{out}");
        assert!(!out.contains("chunks=morning"), "{out}");
        let one = closers(&brain, 1);
        assert!(one.contains("shown=1 of 2 days"), "{one}");
        assert!(one.contains("chunks=next") && !one.contains("evening"), "{one}");
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quiet_days_are_read_only_gaps_between_episode_days() {
        use crate::brain::Episode;
        let dir = std::env::temp_dir().join(format!("qumi-quiet-days-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        let empty = quiet_days(&brain, 14);
        assert!(empty.contains("quiet_days=(none yet"), "{empty}");
        let day = 86400u64;
        let base = 1_700_000_000 / day * day;
        let ep = |d: u64| Episode { unix: base + d * day + 60, source: "talk".into(), chunks: vec!["moon".into()] };
        // Touching days only: honestly no quiet stretch.
        brain.episodes = vec![ep(0), ep(1)];
        let none = quiet_days(&brain, 14);
        assert!(none.contains("quiet_stretches=0"), "{none}");
        assert!(none.contains("quiet_days=(none"), "{none}");
        // Days 0,1 then 5 (3 quiet: 2..4) then 7 (1 quiet: 6);
        // out of order + same-day duplicate change nothing.
        brain.episodes = vec![ep(7), ep(0), ep(5), ep(1), ep(5)];
        let out = quiet_days(&brain, 14);
        assert!(out.contains("UTC days"), "{out}");
        assert!(out.contains("episode_days=4 quiet_stretches=2 quiet_days_total=4 longest_quiet_days=3"), "{out}");
        assert!(out.contains("days=3"), "{out}");
        assert!(out.contains("days=1"), "{out}");
        // Limit keeps the newest stretch only.
        let one = quiet_days(&brain, 1);
        assert!(one.contains("shown=1 of 2"), "{one}");
        assert!(one.contains(" days=1 next_episode_day=") && !one.contains(" days=3 next_episode_day="), "{one}");
        // Read-only: no diary file written.
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sleep_receipt_facts_roundtrip_and_honest_gap() {
        let dir = std::env::temp_dir().join(format!("qumi-sleep-receipt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        // Older/newborn brain: honest gap, last_sleep kept separate.
        brain.last_sleep_unix = 1_700_000_000;
        let empty = sleep_receipt(&brain);
        assert!(empty.contains("last_consolidation=(none recorded yet"), "{empty}");
        assert!(empty.contains("counts=not recorded"), "{empty}");
        // A real consolidation records its own receipt.
        for _ in 0..3 {
            brain.learn(&chunk("the cat sleeps soft"));
        }
        let report = brain.consolidate();
        let out = sleep_receipt(&brain);
        assert!(out.contains(&format!("replayed={}", report.replayed)), "{out}");
        assert!(out.contains(&format!("strengthened={}", report.strengthened)), "{out}");
        assert!(out.contains("episodes_since_sleep=0"), "{out}");
        assert!(!diary_path(&store).exists());
        // Persistence roundtrip; receipt survives save/load exactly.
        store.save(&brain).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.last_consolidation, brain.last_consolidation);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn confidence_history_facts_cap_and_roundtrip() {
        let dir = std::env::temp_dir().join(format!("qumi-confidence-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        // Older/empty history: honest gap, last_confidence separate.
        brain.last_confidence = 0.42;
        let empty = confidence(&brain);
        assert!(empty.contains("confidence_history=(none yet"), "{empty}");
        assert!(empty.contains("last_confidence=0.42"), "{empty}");
        // Recording: clamped, non-finite dropped, capped newest-last.
        brain.record_confidence(0.20);
        brain.record_confidence(f32::NAN);
        brain.record_confidence(1.7);
        for _ in 0..150 {
            brain.record_confidence(0.50);
        }
        assert_eq!(brain.confidence_log.len(), crate::brain::CONFIDENCE_LOG_CAP);
        assert_eq!(*brain.confidence_log.last().unwrap(), 0.50);
        // A real reply records exactly one more fact.
        let before = brain.confidence_log.len();
        let _ = brain.respond_to(&chunk("hello moon"), "talk");
        assert_eq!(brain.confidence_log.len(), before.min(crate::brain::CONFIDENCE_LOG_CAP));
        assert_eq!(
            *brain.confidence_log.last().unwrap(),
            brain.last_confidence.clamp(0.0, 1.0)
        );
        // Facts view + persistence roundtrip; read-only view writes nothing.
        brain.confidence_log = vec![0.20, 0.40, 0.60];
        let out = confidence(&brain);
        assert!(out.contains("recorded_replies=3"), "{out}");
        assert!(out.contains("first=0.20 average=0.40"), "{out}");
        assert!(out.contains("latest=0.60"), "{out}");
        assert!(!diary_path(&store).exists());
        store.save(&brain).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.confidence_log, vec![0.20, 0.40, 0.60]);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn sleep_choices_counts_only_her_own_choices_read_only() {
        use crate::brain::{DecisionRecord, SelfAction};
        let dir = std::env::temp_dir().join(format!("qumi-sleep-choices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        let empty = sleep_choices(&brain);
        assert!(empty.contains("choices=(none yet"), "{empty}");
        assert!(empty.contains("forced qq sleep/dream/nudge are not recorded"), "{empty}");
        let rec = |unix, action| DecisionRecord { unix, action, sleep_score: 0.0, dream_score: 0.0, nudge_score: 0.0, scrape_score: 0.0, idle_secs: 0, episodes_since_sleep: 0 };
        brain.decision_log = vec![
            rec(1_700_000_000, SelfAction::Sleep),
            rec(1_700_100_000, SelfAction::Dream),
            rec(1_700_200_000, SelfAction::Sleep),
            rec(1_700_300_000, SelfAction::Quiet),
        ];
        let before = brain.decision_log.len();
        let out = sleep_choices(&brain);
        assert!(out.contains("decisions_still_logged=4 self_sleep=2 self_dream=1 self_nudge=0 self_scrape_consolidate=0 chose_quiet=1"), "{out}");
        assert!(out.contains("last_choice=quiet"), "{out}");
        assert!(out.contains("only her own choices are counted"), "{out}");
        assert_eq!(brain.decision_log.len(), before, "read-only view changed her log");
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rhythm_is_read_only_per_day_facts_no_streaks() {
        use crate::brain::{DecisionRecord, Episode, SelfAction};
        let dir = std::env::temp_dir().join(format!("qumi-rhythm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        assert!(rhythm(&brain, 14).contains("rhythm=(none yet"));
        let day = 86400u64;
        let base = 1_700_000_000 / day * day;
        brain.episodes = vec![
            Episode { unix: base + 60, source: "talk".into(), chunks: vec!["sky".into()] },
            Episode { unix: base + 120, source: "talk".into(), chunks: vec!["blue".into()] },
            Episode { unix: base + day + 60, source: "qbit:pip".into(), chunks: vec!["moon".into()] },
        ];
        let rec = |unix, action| DecisionRecord { unix, action, sleep_score: 0.0, dream_score: 0.0, nudge_score: 0.0, scrape_score: 0.0, idle_secs: 0, episodes_since_sleep: 0 };
        brain.decision_log = vec![rec(base + 200, SelfAction::Sleep), rec(base + day + 200, SelfAction::Nudge), rec(base + day + 300, SelfAction::Quiet)];
        let out = rhythm(&brain, 14);
        assert!(out.contains("no streaks, no guilt"), "{out}");
        assert!(out.contains("shown=2 of 2 days (3 episodes, 3 decisions"), "{out}");
        assert!(out.contains("episodes=2 sources=talk=2 self_sleep=1 self_dream=0 self_nudge=0"), "{out}");
        assert!(out.contains("episodes=1 sources=qbit:pip=1 self_sleep=0 self_dream=0 self_nudge=1"), "{out}");
        let one = rhythm(&brain, 1);
        assert!(one.contains("shown=1 of 2 days") && one.contains("qbit:pip") && !one.contains("talk=2"), "{one}");
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hours_are_read_only_counts_by_utc_hour() {
        use crate::brain::Episode;
        let dir = std::env::temp_dir().join(format!("qumi-hours-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        let empty = hours(&brain);
        assert!(empty.contains("hours=(none yet"), "{empty}");
        let day = 86400u64;
        let base = 1_700_000_000 / day * day; // a UTC midnight
        let ep = |unix| Episode { unix, source: "talk".into(), chunks: vec!["moon".into()] };
        // 00 twice, 13 twice (one next day), 23 once: tie is named,
        // counts only — no chunk names leak.
        brain.episodes = vec![
            ep(base + 60), ep(base + 1800),
            ep(base + 13 * 3600), ep(base + day + 13 * 3600 + 60),
            ep(base + 23 * 3600),
        ];
        let out = hours(&brain);
        assert!(out.contains("UTC hour"), "{out}");
        assert!(out.contains("episodes=5 active_hours=3 busiest_hour_utc=00,13 busiest_episodes=2"), "{out}");
        assert!(out.contains("hour_utc=00 episodes=2"), "{out}");
        assert!(out.contains("hour_utc=13 episodes=2"), "{out}");
        assert!(out.contains("hour_utc=23 episodes=1"), "{out}");
        assert!(!out.contains("moon"), "{out}");
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sources_are_read_only_counts_by_kind_without_names() {
        use crate::brain::Episode;
        let dir = std::env::temp_dir().join(format!("qumi-sources-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        let empty = sources(&brain);
        assert!(empty.contains("sources=(none yet"), "{empty}");
        let ep = |source: &str| Episode {
            unix: 1_700_000_000,
            source: source.into(),
            chunks: vec!["moon".into()],
        };
        // talk x2, file x2 (different names), qbit x1, odd kind x1:
        // tie named, kinds only — no file/QBit/chunk names leak.
        brain.episodes = vec![
            ep("talk"), ep("talk"),
            ep("file:secret-notes.txt"), ep("file:diary-draft.md"),
            ep("qbit:pip"), ep("weird source!"),
        ];
        let out = sources(&brain);
        assert!(out.contains("episodes=6 source_kinds=4 busiest_source=file,talk busiest_episodes=2"), "{out}");
        assert!(out.contains("source=file episodes=2"), "{out}");
        assert!(out.contains("source=qbit episodes=1"), "{out}");
        assert!(out.contains("source=other episodes=1"), "{out}");
        for leak in ["secret", "diary-draft", "pip", "moon", "weird"] {
            assert!(!out.contains(leak), "{leak} leaked: {out}");
        }
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ages_are_read_only_counts_by_last_seen_without_names() {
        let dir = std::env::temp_dir().join(format!("qumi-ages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let mut brain = store.load().unwrap();
        let now = 1_700_000_000u64;
        let empty = ages(&brain, now);
        assert!(empty.contains("ages=(none yet"), "{empty}");
        let day = 86400u64;
        let add = |brain: &mut Brain, name: &str, last: u64| {
            let mut n = crate::brain::Node::new(0.5, 1);
            n.last_seen_unix = last;
            brain.nodes.insert(name.into(), n);
        };
        add(&mut brain, "moon", now - 3600);
        add(&mut brain, "cloud", now - day);
        add(&mut brain, "river", now - 7 * day);
        add(&mut brain, "stone", now - 30 * day);
        add(&mut brain, "mystery", 0);
        add(&mut brain, "future", now + day);
        let out = ages(&brain, now);
        assert!(out.contains("chunks=6 fresh_under_1d=1 recent_1_to_6d=1 settled_7_to_29d=1 old_30d_plus=1 unknown_last_seen=1 clock_ahead=1"), "{out}");
        assert!(out.contains("first-seen is not recorded"), "{out}");
        for leak in ["moon", "cloud", "river", "stone", "mystery", "future"] {
            assert!(!out.contains(leak), "{leak} leaked: {out}");
        }
        assert!(!diary_path(&store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn sample_diary(name: &str) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("qumi-diary-search-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        store.setup().unwrap();
        let entries = [
            "--- 2026-12-01 (unix 1) mood=-0.60\n[facts]\nmood=-0.60 curiosity=0.50\n[Qumi fragment] Rain and the moon on the roof tonight",
            "--- 2026-12-02 (unix 2) mood=0.10\n[facts]\nmood=0.10 curiosity=0.40\n[Qumi fragment] Moon bright over the river",
            "--- 2026-12-03 (unix 3) mood=0.75\n[facts]\nmood=0.75 curiosity=0.60\n[Qumi fragment] Rain stopped and the MOON came out",
            "--- 2026-12-04 (unix 4) mood=-0.30\n[facts]\nmood=-0.30 curiosity=0.30\n[Qumi fragment] Cold wind by the river",
            "--- 2026-12-05 (unix 5) mood=0.30\n[facts]\nmood=0.30 curiosity=0.70\n[Qumi fragment] Warm tea and the moon",
        ];
        for e in entries {
            append_entry(&store, e).unwrap();
        }
        let path = diary_path(&store);
        (store, path)
    }

    #[test]
    fn search_finds_all_words_any_case_newest_first_with_limit_read_only() {
        let (store, path) = sample_diary("search");
        let before = std::fs::read(&path).unwrap();
        // All words, any case: two hits, newest first.
        let out = search_diary(&store, &["MOON".into(), "rain".into()], None, 20);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "lines searched=5 lines matched=2 shown=2 (newest first, read-only)", "{out}");
        assert!(lines[1].contains("unix 3") && lines[1].contains("Rain stopped"), "{out}");
        assert!(lines[2].contains("unix 1") && lines[2].contains("Rain and the moon on the roof"), "{out}");
        assert_eq!(lines.len(), 3, "one line per hit: {out}");
        // Limit keeps the newest hit only.
        let one = search_diary(&store, &["moon".into()], None, 1);
        assert!(one.contains("lines matched=4 shown=1"), "{one}");
        assert!(one.contains("unix 5") && !one.contains("unix 3") && !one.contains("unix 2"), "{one}");
        // No match still reports counts honestly.
        let none = search_diary(&store, &["zebra".into()], None, 20);
        assert!(none.contains("lines searched=5 lines matched=0 shown=0"), "{none}");
        assert_eq!(none.lines().count(), 1, "{none}");
        // Read-only: diary file is byte-for-byte unchanged and no brain was saved.
        let after = std::fs::read(&path).unwrap();
        assert_eq!(before, after, "search changed the diary file");
        let _ = std::fs::remove_dir_all(store.dir);
        // Missing diary file: honest zeros, nothing created.
        let dir = std::env::temp_dir().join(format!("qumi-diary-search-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let empty_store = Store::new(dir.clone());
        let miss = search_diary(&empty_store, &["moon".into()], None, 20);
        assert!(miss.contains("lines searched=0 lines matched=0 shown=0"), "{miss}");
        assert!(!diary_path(&empty_store).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mood_filter_keeps_only_lines_in_each_band() {
        let (store, path) = sample_diary("mood");
        let before = std::fs::read(&path).unwrap();
        // low: -0.60 and -0.30 (boundary counts as low).
        let low = search_diary(&store, &[], Some(MoodBand::Low), 20);
        assert!(low.contains("lines matched=2 shown=2"), "{low}");
        assert!(low.contains("unix 4") && low.contains("unix 1"), "{low}");
        assert!(!low.contains("unix 2") && !low.contains("unix 3") && !low.contains("unix 5"), "{low}");
        // mid: 0.10 only.
        let mid = search_diary(&store, &[], Some(MoodBand::Mid), 20);
        assert!(mid.contains("lines matched=1 shown=1"), "{mid}");
        assert!(mid.contains("unix 2") && mid.contains("mood=0.10"), "{mid}");
        // high: 0.75 and 0.30 (boundary counts as high).
        let high = search_diary(&store, &[], Some(MoodBand::High), 20);
        assert!(high.contains("lines matched=2 shown=2"), "{high}");
        assert!(high.contains("unix 5") && high.contains("unix 3"), "{high}");
        assert!(!high.contains("unix 2") && !high.contains("unix 1") && !high.contains("unix 4"), "{high}");
        // Band parse accepts only the three names.
        assert_eq!(MoodBand::parse("low"), Some(MoodBand::Low));
        assert_eq!(MoodBand::parse("mid"), Some(MoodBand::Mid));
        assert_eq!(MoodBand::parse("high"), Some(MoodBand::High));
        assert_eq!(MoodBand::parse("happy"), None);
        // Read-only: file unchanged.
        assert_eq!(before, std::fs::read(&path).unwrap(), "mood filter changed the diary file");
        let _ = std::fs::remove_dir_all(store.dir);
    }

    #[test]
    fn search_and_mood_work_together() {
        let (store, path) = sample_diary("both");
        let before = std::fs::read(&path).unwrap();
        // "moon" alone hits entries 1, 2, 3, 5; high keeps 3 and 5.
        let high = search_diary(&store, &["moon".into()], Some(MoodBand::High), 20);
        assert!(high.contains("lines searched=5 lines matched=2 shown=2"), "{high}");
        assert!(high.contains("unix 5") && high.contains("unix 3") && !high.contains("unix 2"), "{high}");
        // "rain" + high keeps only entry 3.
        let rain_high = search_diary(&store, &["RAIN".into()], Some(MoodBand::High), 20);
        assert!(rain_high.contains("lines matched=1 shown=1"), "{rain_high}");
        assert!(rain_high.contains("unix 3") && !rain_high.contains("unix 1"), "{rain_high}");
        // "moon" + low keeps only entry 1.
        let moon_low = search_diary(&store, &["moon".into()], Some(MoodBand::Low), 20);
        assert!(moon_low.contains("lines matched=1 shown=1") && moon_low.contains("unix 1"), "{moon_low}");
        // A word that exists only in a non-low line gives an honest zero.
        let tea_low = search_diary(&store, &["tea".into()], Some(MoodBand::Low), 20);
        assert!(tea_low.contains("lines matched=0 shown=0"), "{tea_low}");
        assert_eq!(tea_low.lines().count(), 1, "{tea_low}");
        // "river" + mid keeps only entry 2.
        let river_mid = search_diary(&store, &["River".into()], Some(MoodBand::Mid), 20);
        assert!(river_mid.contains("lines matched=1 shown=1") && river_mid.contains("unix 2"), "{river_mid}");
        assert_eq!(before, std::fs::read(&path).unwrap(), "combined filter changed the diary file");
        let _ = std::fs::remove_dir_all(store.dir);
    }
}

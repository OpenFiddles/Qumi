//! qq — Qumi's one tiny package.
//! Commands: qq setup | qq (talk) | qq say "..." | qq stats |
//!           qq scrape-internet | qq export | qq import
//! Std-only ANSI TUI for the heartbeat: ratatui+crossterm would be pretty,
//! but zero dependencies keeps the binary tiny and Termux build simple.
//! Her spoken tokens are generated from learned associations only —
//! UI labels below are the shell talking, never Qumi's lines.

mod agent;
mod autonomy;
mod backup;
mod body;
mod brain;
mod config;
mod media;
mod think;
mod scrape;
mod chunker;
mod completions;
mod diary;
mod files;
mod growth;
mod life;
mod model;
mod quant;
mod restore;
mod tools;
mod work;
mod neurons;
mod qbits;
mod senses;
mod serve;
mod store;
mod train;
mod verify;
mod version;

use std::io::{BufRead, Write};
use std::path::PathBuf;

const SKY: &str = "\x1b[38;5;117m";
const EMBER: &str = "\x1b[38;5;209m";
const DIM: &str = "\x1b[2m";
const RESET: &str = "\x1b[0m";

fn data_dir(args: &[String]) -> PathBuf {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--data-dir" {
            if let Some(p) = args.get(i + 1) {
                return PathBuf::from(p);
            }
        }
        i += 1;
    }
    // Portable desktop: qq.data/ beside the exe (or --portable)
    // wins over QUMI_HOME/~/.qumi. Explicit --data-dir wins overall.
    let portable_flag = args.iter().any(|a| a == "--portable");
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if let Some(dir) = agent::portable_dir(exe_dir, portable_flag) {
                return dir;
            }
        }
    }
    if let Ok(p) = std::env::var("QUMI_HOME") {
        return PathBuf::from(p);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".qumi")
}

fn main() {
    // v0.6.1 native crash capture: panic hook appends to crash.log
    // (QQ_CRASH_LOG or <data-dir>/crash.log) before abort, so
    // Settings can show why libqq.so died. OOM/SIGKILL can't be
    // hooked — Android side logs exit/stderr for those.
    {
        let args0: Vec<String> = std::env::args().skip(1).collect();
        let crash_path = std::env::var("QQ_CRASH_LOG")
            .map(PathBuf::from)
            .unwrap_or_else(|_| data_dir(&args0).join("crash.log"));
        std::panic::set_hook(Box::new(move |info| {
            let msg = format!(
                "panic unix={} thread={:?} location={} payload={}\n",
                life::now_unix(),
                std::thread::current().name().unwrap_or("?"),
                info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                    .unwrap_or_else(|| "unknown".into()),
                info.payload().downcast_ref::<&str>().map(|s| s.to_string())
                    .or_else(|| info.payload().downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "non-string panic".into()),
            );
            eprint!("{msg}");
            if let Some(parent) = crash_path.parent() {
                let _ = store::create_private_dir_all(parent);
            }
            use std::io::Write as _;
            let mut opts = std::fs::OpenOptions::new();
            opts.create(true).append(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600); // born owner-only, like her brain files
            }
            if let Ok(mut f) = opts.open(&crash_path) {
                let _ = f.write_all(msg.as_bytes());
            }
        }));
    }
    // Stack guard: run on a 32MB-stack thread.
    let child = std::thread::Builder::new()
        .name("qumi-main".into())
        .stack_size(32 * 1024 * 1024)
        .spawn(real_main)
        .expect("spawn qumi main thread");
    if child.join().is_err() {
        std::process::exit(101);
    }
}

fn real_main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let store = store::Store::new(data_dir(&raw_args));
    let home_kind = data_home_kind(&raw_args);
    // --portable is consumed by data_dir; strip it for subcommands.
    let args: Vec<String> = raw_args.into_iter().filter(|a| a != "--portable").collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("talk");

    match cmd {
        "setup" => setup_qumi(&store, &args),
        "stats" if args.iter().any(|a| a == "--link-health") => {
            // Counts-only link health; never births her to report,
            // and never prunes — sleep stays her own choice.
            if store.is_born() {
                let brain = store.load().expect("load Qumi");
                print!("{}", brain.link_health());
            } else {
                println!("qumi not-born-yet (run: qq setup)");
            }
        }
        "stats" if args.iter().any(|a| a == "--sequence-health") => {
            // Counts-only sequence health; never births her to
            // report, and never prunes — sleep stays her choice.
            if store.is_born() {
                let brain = store.load().expect("load Qumi");
                print!("{}", brain.sequence_health());
            } else {
                println!("qumi not-born-yet (run: qq setup)");
            }
        }
        "stats" if args.iter().any(|a| a == "--tiny") => {
            // One counts-only line; never births her just to report.
            if store.is_born() {
                let brain = store.load().expect("load Qumi");
                print!("{}", brain.tiny_stats());
            } else {
                println!("qumi not-born-yet (run: qq setup)");
            }
        }
        "stats" => {
            ensure_born(&store);
            let brain = store.load().expect("load Qumi");
            println!("{SKY}Qumi{RESET} (self-human-model, heartbeat 0.6.1)");
            if let Some(birthday) = store.birthday_unix() {
                println!("  birthday     : {} ({})",
                    store::format_date(birthday),
                    store::age_text(birthday, life::now_unix()));
            }
            println!("  chunks known : {}", brain.nodes.len());
            println!("  associations : {}", brain.edges.len());
            println!("  transitions  : {}", brain.transitions.len());
            println!("  compounds    : {}", brain.compounds.len());
            println!("  pred. errors : {}", brain.prediction_errors);
            println!("  confidence   : {:.2}", brain.last_confidence);
            println!("  exchanges    : {}", brain.exchanges);
            println!("  mood         : {:.2}", brain.mood);
            println!("  curiosity    : {:.2}", brain.curiosity);
            println!("  sources      : {}", brain.sources.len());
            println!("  episodes     : {}", brain.episodes.len());
            println!("  since sleep  : {} episodes, {} prediction errors",
                brain.episodes_since_sleep, brain.prediction_errors_since_sleep);
            if let Some(d) = brain.decision_log.last() {
                println!("  last decision: {} (sleep {:.2} dream {:.2} nudge {:.2} scrape {:.2})",
                    d.action.name(), d.sleep_score, d.dream_score, d.nudge_score, d.scrape_score);
            }
            println!("  qbits        : {}", if qbits::qbits_enabled(&store) {
                format!("enabled ({})", qbits::list_qbits(&store).join(", "))
            } else { "off (enable in setup: qq setup --qbits)".to_string() });
            println!("  dreams       : {}", brain.dream_log.len());
            if let Some(last) = brain.episodes.last() {
                println!("  last episode : {} via {}", last.unix, last.source);
            }
            let shard_dir = store.dir.join("shards");
            if shard_dir.exists() {
                let count = std::fs::read_dir(&shard_dir).map(|d| d.count()).unwrap_or(0);
                println!("  shards       : {count} files (budget {} bytes)", life::weights_budget_bytes(&store));
            }
            for src in &brain.sources {
                println!("    - {src}");
            }
            let roles: Vec<String> = brain.role_clusters().iter()
                .filter(|c| c.len() >= 2).take(6)
                .map(|c| c.join("/")).collect();
            println!("  role clusters: {}", if roles.is_empty() { "none yet".into() } else { roles.join(" · ") });
            let fading = brain.fading_chunks(life::now_unix());
            println!("  fading       : {}", if fading.is_empty() { "nothing fading".into() } else { fading.join(", ") });
            println!("  eval runs    : {}", brain.eval_log.len());
            if !brain.eval_log.is_empty() {
                println!("  growth chart:");
                println!("{}", growth::growth_chart(&brain));
            }
            println!("  body stage   : {}", body::development_stage(
                store.birthday_unix().map(|bd| life::now_unix().saturating_sub(bd)/86400).unwrap_or(0),
                brain.nodes.len(), None));
            println!("  heartbeat    : {:.0} bpm-ish ({} ticks)", brain.body.heartbeat_bpm(), brain.body.heartbeats);
            println!("  nervous      : {} signals, reflex {} / deliberate {}",
                brain.body.signals_total, brain.body.reflex_count, brain.body.deliberate_count);
            println!("  hormones     : qu-dopamine {:.2} qu-serotonin {:.2} qu-cortisol {:.2} qu-melatonin {:.2}",
                brain.body.qu_dopamine, brain.body.qu_serotonin, brain.body.qu_cortisol, brain.body.qu_melatonin);
            println!("  metabolism   : energy {:.2} hunger {:.2}", brain.body.energy, brain.body.hunger());
            println!("  home         : {}", store.dir.display());
            println!("  brain size   : {:.2} MB", agent::dir_size_bytes(&store.dir) as f64 / 1_048_576.0);
            if let Some(warning) = agent::brain_size_warning(&store) {
                println!("  {warning}");
            }
            println!("  {}", brain.memory_estimate_line());
        }
        "say" => {
            ensure_born(&store);
            let stream = args.iter().any(|a| a == "--stream");
            let show_think = args.iter().any(|a| a == "--think");
            let dry_run = args.iter().any(|a| a == "--dry-run");
            let mut words = Vec::new();
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--data-dir" {
                    i += 2; // skip flag and its value — not words for Qumi
                    continue;
                }
                if args[i] == "--stream" || args[i] == "--think" || args[i] == "--dry-run" {
                    i += 1;
                    continue;
                }
                words.push(args[i].clone());
                i += 1;
            }
            let text = words.join(" ");
            let mut brain = store.load().expect("load Qumi");
            if dry_run {
                // Preview on a clone; save nothing, teach nothing.
                println!("{SKY}dry-run preview{RESET} {DIM}([facts] + her [Qumi fragment]; nothing kept){RESET}");
                print!("{}", brain.dry_run_preview(&text));
            } else if stream {
                respond_stream_ndjson(&mut brain, &text);
            } else {
                respond_think(&mut brain, &text, false, show_think);
            }
            if !dry_run {
                store.save(&brain).expect("save Qumi");
            }
        }
        "config" => config_qumi(&store, &args),
        "media" => media_qumi(&store, &args),
        "scrape-internet" => scrape_internet(&store, &args),
        "export" => export_neurons(&store, &args),
        "import" => import_neurons(&store, &args),
        "serve" => serve_qumi(&store, &args),
        "sleep" => sleep_qumi(&store),
        "dream" => dream_qumi(&store, &args),
        "nudge" => nudge_qumi(&store),
        "shards" => shards_qumi(&store, &args),
        "automate" => automate_qumi(&store, &args),
        "tool" => tool_qumi(&store, &args),
        "tools" => tools_qumi(&store, &args),
        "work" => work_qumi(&store, &args),
        "think-train" => think_train_qumi(&store, &args),
        "pc" => pc_qumi(&store, &args),
        "create" => create_qumi(&store, &args),
        "bake-train" => bake_qumi(&store, &args),
        "daemon" => daemon_qumi(&store, &args),
        "train" => train_qumi(&store, &args),
        "qbit" => qbit_qumi(&store, &args),
        "flairiumos" => {
            ensure_born(&store);
            match senses::flairiumos_setup(&store) {
                Ok(report) => println!("{SKY}qq flairiumos{RESET}\n{report}"),
                Err(e) => { eprintln!("flairiumos failed: {e}"); std::process::exit(1); }
            }
        }
        "termux-setup" => {
            ensure_born(&store);
            match senses::termux_setup(&store, &senses::current_env()) {
                Ok(report) => println!("{SKY}qq termux-setup{RESET}\n{report}"),
                Err(e) => { eprintln!("termux-setup failed: {e}"); std::process::exit(1); }
            }
        }
        "learn-code" => learn_code_qumi(&store, &args),
        "learn-files" => learn_files_qumi(&store, &args),
        "eval" => eval_qumi(&store),
        "learn-repo" => learn_repo_qumi(&store, &args),
        "ask-tool" => ask_tool_qumi(&store, &args),
        "sync" => sync_qumi(&store, &args),
        "see" => see_qumi(&store, &args),
        "voice" => voice_qumi(&store, &args),
        "diary" => {
            let has_search = args.iter().any(|a| a == "--search");
            let mood_pos = args.iter().position(|a| a == "--mood");
            if has_search || mood_pos.is_some() {
                // Read-only lookup in diary.txt: no entry written, no brain loaded or saved.
                let mood = match mood_pos {
                    Some(pos) => match args.get(pos + 1).and_then(|v| diary::MoodBand::parse(v)) {
                        Some(band) => Some(band),
                        None => {
                            eprintln!("--mood needs low, mid or high");
                            std::process::exit(1);
                        }
                    },
                    None => None,
                };
                let mut words: Vec<String> = Vec::new();
                if has_search {
                    let pos = args.iter().position(|a| a == "--search").unwrap();
                    for arg in args.iter().skip(pos + 1) {
                        if arg.starts_with("--") {
                            break;
                        }
                        words.push(arg.clone());
                    }
                    if words.is_empty() {
                        eprintln!("--search needs at least one word");
                        std::process::exit(1);
                    }
                }
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(20)
                    .max(1);
                print!("{}", diary::search_diary(&store, &words, mood, limit));
            } else if args.iter().any(|a| a == "--ages") && !store.is_born() {
                // Read-only counts; never births her just to look.
                println!("{SKY}Qumi's chunk ages{RESET} {DIM}([facts] only, by last-seen — counts only){RESET}");
                println!("[facts] chunk ages by last-seen time (read-only \u{2014} counts only, no names, first-seen is not recorded)");
                println!("ages=(none yet \u{2014} she is not born here yet (qq setup))");
            } else {
            let mut brain = load_brain(&store);
            if args.iter().any(|a| a == "--firsts") {
                // Read-only milestones; writes no entry, saves nothing.
                print!("{SKY}Qumi's first-times{RESET} {DIM}([facts] only, from her own logs){RESET}\n{}", diary::firsts(&brain));
            } else if args.iter().any(|a| a == "--confidence") {
                // Read-only confidence facts; writes no entry, saves nothing.
                print!("{SKY}Qumi's confidence growth{RESET} {DIM}([facts] only, plain numbers — no streaks, no guilt){RESET}\n{}", diary::confidence(&brain));
            } else if args.iter().any(|a| a == "--openers") {
                // Read-only first-episode-of-day facts; writes no entry, saves nothing.
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(14).clamp(1, 100);
                print!("{SKY}Qumi's day openers{RESET} {DIM}([facts] only, first episode each UTC day — no streaks, no guilt){RESET}\n{}", diary::openers(&brain, limit));
            } else if args.iter().any(|a| a == "--closers") {
                // Read-only last-episode-of-day facts; writes no entry, saves nothing, forces no sleep.
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(14).clamp(1, 100);
                print!("{SKY}Qumi's day closers{RESET} {DIM}([facts] only, last episode each UTC day — no streaks, no guilt){RESET}\n{}", diary::closers(&brain, limit));
            } else if args.iter().any(|a| a == "--quiet-days") {
                // Read-only quiet-stretch facts; writes/saves nothing, forces no nudge.
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(14).clamp(1, 100);
                print!("{SKY}Qumi's quiet days{RESET} {DIM}([facts] only, gaps between episode UTC days \u{2014} no streaks, no guilt){RESET}\n{}", diary::quiet_days(&brain, limit));
            } else if args.iter().any(|a| a == "--ages") {
                // Read-only last-seen age counts; writes/saves nothing, names never shown.
                print!("{SKY}Qumi's chunk ages{RESET} {DIM}([facts] only, by last-seen \u{2014} counts only, no names){RESET}\n{}", diary::ages(&brain, life::now_unix()));
            } else if args.iter().any(|a| a == "--sources") {
                // Read-only episode-by-source-kind counts; writes/saves nothing, names never shown.
                print!("{SKY}Qumi's sources{RESET} {DIM}([facts] only, episodes by source kind \u{2014} counts only){RESET}\n{}", diary::sources(&brain));
            } else if args.iter().any(|a| a == "--hours") {
                // Read-only episode-by-UTC-hour counts; writes/saves nothing, forces no schedule.
                print!("{SKY}Qumi's hours{RESET} {DIM}([facts] only, episodes by UTC hour \u{2014} no streaks, no guilt){RESET}\n{}", diary::hours(&brain));
            } else if args.iter().any(|a| a == "--rhythm") {
                // Read-only per-day rhythm facts; writes/saves nothing, forces nothing.
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(14).clamp(1, 100);
                print!("{SKY}Qumi's rhythm{RESET} {DIM}([facts] only, per UTC day — no streaks, no guilt){RESET}\n{}", diary::rhythm(&brain, limit));
            } else if args.iter().any(|a| a == "--sleep-choices") {
                // Read-only her-own-choices counts; writes/saves nothing, forces nothing.
                print!("{SKY}Qumi's own choices{RESET} {DIM}([facts] only, from her decision log — sleep stays her call){RESET}\n{}", diary::sleep_choices(&brain));
            } else if args.iter().any(|a| a == "--sleep") {
                // Read-only consolidation receipt; writes/saves nothing, forces no sleep.
                print!("{SKY}Qumi's sleep receipt{RESET} {DIM}([facts] only, last consolidation — sleep stays her call){RESET}\n{}", diary::sleep_receipt(&brain));
            } else if args.iter().any(|a| a == "--wobbly") {
                // Read-only weakest links; writes no entry, saves nothing.
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                print!("{SKY}Qumi's wobbliest links{RESET} {DIM}([facts] only, weakest first — reteach with yes/no){RESET}\n{}", diary::wobbly(&brain, limit));
            } else {
                match diary::diary(&store, &mut brain, 5) {
                    Ok(entries) => print!("{SKY}Qumi's diary{RESET} {DIM}([facts] = system facts, [Qumi fragment] = her generated words){RESET}\n{entries}"),
                    Err(e) => { eprintln!("diary failed: {e}"); std::process::exit(1); }
                }
            }
            }
        }
        "chunks" => {
            // Read-only: load, report, save nothing.
            let brain = load_brain(&store);
            if args.iter().any(|a| a == "--sleepy") {
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                let sleepy = brain.sleepy_chunks(life::now_unix(), limit);
                println!("{SKY}Qumi's sleepiest chunks{RESET} {DIM}([facts] coldest first, read-only — reteach favorites, nothing auto-pruned){RESET}");
                if sleepy.is_empty() {
                    println!("  none yet — no chunk has a recorded last-seen time");
                }
                for (name, age_days, importance, seen, retention) in sleepy {
                    println!("  {name} · last seen {age_days:.1}d ago · importance {importance:.2} · seen {seen}x · retention {retention:.2}");
                }
            } else if args.iter().any(|a| a == "--newest") {
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                let newest = brain.newest_chunks(life::now_unix(), limit);
                println!("{SKY}Qumi's freshest chunks{RESET} {DIM}([facts] most recently seen first, read-only — reteach fresh ones while they stick, nothing changed){RESET}");
                if newest.is_empty() {
                    println!("  none yet — no chunk has a recorded last-seen time");
                }
                for (name, age_days, seen, importance) in newest {
                    let fresh = if seen <= 1 { " · fresh!" } else { "" };
                    println!("  {name} · last seen {age_days:.2}d ago · seen {seen}x · importance {importance:.2}{fresh}");
                }
            } else if args.iter().any(|a| a == "--lonely") {
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                let lonely = brain.lonely_chunks(limit);
                println!("{SKY}Qumi's lonely chunks{RESET} {DIM}([facts] known but no links yet, most-seen first, read-only — teach one beside a friend, nothing auto-linked){RESET}");
                if lonely.is_empty() {
                    println!("  none — every chunk she knows has at least one link (or she knows only her seeds yet)");
                }
                for (name, seen, importance) in lonely {
                    println!("  {name} · seen {seen}x · importance {importance:.2} · no links yet");
                }
            } else if args.iter().any(|a| a == "--hubs") {
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                let hubs = brain.hub_chunks(limit);
                println!("{SKY}Qumi's hub chunks{RESET} {DIM}([facts] most-connected first, read-only \u{2014} teach around them, nothing auto-linked or pruned){RESET}");
                if hubs.is_empty() {
                    println!("  none yet \u{2014} no chunk has a recorded link yet");
                }
                for (name, neighbors, strength, seen, importance) in hubs {
                    println!("  {name} \u{b7} {neighbors} neighbors \u{b7} link strength {strength:.2} \u{b7} seen {seen}x \u{b7} importance {importance:.2}");
                }
            } else if let Some(word) = args.windows(2)
                .find(|w| w[0] == "--neighbors")
                .map(|w| w[1].clone())
            {
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                println!("{SKY}Qumi's neighbors for '{word}'{RESET} {DIM}([facts] strongest link first, read-only — reteach wobbly links, nothing changed){RESET}");
                match brain.chunk_neighbors(&word, limit) {
                    None => println!("  none yet — she does not know that chunk yet (teach her: qq say \"...\")"),
                    Some(neighbors) if neighbors.is_empty() => {
                        println!("  she knows '{word}', but no links to it are recorded yet")
                    }
                    Some(neighbors) => {
                        for (name, outgoing, incoming) in neighbors {
                            let mut parts = Vec::new();
                            if let Some(w) = outgoing { parts.push(format!("{word} -> {name} {w:.2}")); }
                            if let Some(w) = incoming { parts.push(format!("{name} -> {word} {w:.2}")); }
                            println!("  {name} · {}", parts.join(" · "));
                        }
                    }
                }
            } else if let Some(word) = args.windows(2)
                .find(|w| w[0] == "--bridges")
                .map(|w| w[1].clone())
            {
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                println!("{SKY}Qumi's two-step bridges from '{word}'{RESET} {DIM}([facts] exactly two hops, weakest hop first shown, read-only \u{2014} teach around near-connections, nothing auto-linked){RESET}");
                match brain.chunk_bridges(&word, limit) {
                    None => println!("  none yet \u{2014} she does not know that chunk yet (teach her: qq say \"...\")"),
                    Some(bridges) if bridges.is_empty() => {
                        println!("  she knows '{word}', but no chunk sits exactly two hops away yet")
                    }
                    Some(bridges) => {
                        for (far, via, weakest, first, second) in bridges {
                            println!("  {far} \u{b7} via {via} \u{b7} {word}~{via} {first:.2} \u{b7} {via}~{far} {second:.2} \u{b7} weakest hop {weakest:.2}");
                        }
                    }
                }
            } else if let Some(word) = args.windows(2)
                .find(|w| w[0] == "--next")
                .map(|w| w[1].clone())
            {
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                println!("{SKY}Qumi's next chunks after '{word}'{RESET} {DIM}([facts] recorded sequence followers, strongest total first, read-only \u{2014} reteach wobbly sequences, nothing auto-taught){RESET}");
                match brain.chunk_next(&word, limit) {
                    None => println!("  none yet \u{2014} she does not know that chunk yet (teach her: qq say \"...\")"),
                    Some(next) if next.is_empty() => {
                        println!("  she knows '{word}', but no chunk is recorded following it yet")
                    }
                    Some(next) => {
                        for (name, total, contexts, best_prev, best_w) in next {
                            println!("  {name} \u{b7} total {total:.2} \u{b7} {contexts} context(s) \u{b7} strongest: {best_prev} {word} -> {name} {best_w:.2}");
                        }
                    }
                }
            } else if let Some(word) = args.windows(2)
                .find(|w| w[0] == "--prev")
                .map(|w| w[1].clone())
            {
                let limit = args.windows(2)
                    .find(|w| w[0] == "--limit")
                    .and_then(|w| w[1].parse::<usize>().ok())
                    .unwrap_or(12).clamp(1, 100);
                println!("{SKY}Qumi's previous chunks before '{word}'{RESET} {DIM}([facts] recorded sequence predecessors, strongest total first, read-only \u{2014} reteach wobbly sequences, nothing auto-taught){RESET}");
                match brain.chunk_prev(&word, limit) {
                    None => println!("  none yet \u{2014} she does not know that chunk yet (teach her: qq say \"...\")"),
                    Some(prev) if prev.is_empty() => {
                        println!("  she knows '{word}', but no chunk is recorded before it yet")
                    }
                    Some(prev) => {
                        for (name, total, contexts, best_next, best_w) in prev {
                            println!("  {name} \u{b7} total {total:.2} \u{b7} {contexts} context(s) \u{b7} strongest: {name} {word} -> {best_next} {best_w:.2}");
                        }
                    }
                }
            } else {
                println!("usage: qq chunks --sleepy [--limit N]  coldest chunks, read-only");
                println!("       qq chunks --newest [--limit N]  freshest chunks, read-only");
                println!("       qq chunks --lonely [--limit N]  known chunks with no links yet, read-only");
                println!("       qq chunks --hubs [--limit N]  most-connected chunks, read-only");
                println!("       qq chunks --neighbors <word> [--limit N]  strongest links of one chunk, read-only");
                println!("       qq chunks --bridges <word> [--limit N]  chunks exactly two hops away, read-only");
                println!("       qq chunks --next <word> [--limit N]  chunks recorded following a chunk, read-only");
                println!("       qq chunks --prev <word> [--limit N]  chunks recorded before a chunk, read-only");
            }
        }
        "check-links" => {
            // Read-only integrity peek: never births, repairs,
            // prunes, teaches, or saves anything.
            if !store.is_born() {
                println!("{SKY}Qumi link check{RESET} {DIM}([facts] read-only — nothing repaired or pruned){RESET}");
                println!("  none yet — she is not born here yet (qq setup)");
            } else {
                let brain = store.load().expect("load Qumi");
                println!("{SKY}Qumi link check{RESET} {DIM}([facts] read-only — nothing repaired or pruned){RESET}");
                print!("{}", brain.check_links().render());
            }
        }
        "why" => {
            // Read-only: load, report, save nothing.
            let brain = load_brain(&store);
            if args.iter().any(|a| a == "--last") {
                println!("{SKY}why she said that{RESET} {DIM}([facts] only, read-only — link weights are now, confidence is from then){RESET}");
                print!("{}", brain.why_last());
            } else {
                println!("usage: qq why --last  labeled facts behind her last reply, read-only");
            }
        }
        "play" => {
            // Read-only game over her last reply: load, report,
            // save nothing. Guessing teaches/changes nothing.
            let brain = load_brain(&store);
            match (args.get(1).map(|s| s.as_str()), args.get(2).map(|s| s.as_str())) {
                (Some("echo-or-new"), None) => {
                    println!("{SKY}echo or new?{RESET} {DIM}([Qumi fragment] + [facts], read-only — guessing teaches nothing){RESET}");
                    print!("{}", brain.echo_or_new(None));
                }
                (Some("echo-or-new"), Some("echo")) => print!("{}", brain.echo_or_new(Some(true))),
                (Some("echo-or-new"), Some("new")) => print!("{}", brain.echo_or_new(Some(false))),
                (Some("question-word"), None) => {
                    println!("{SKY}question word?{RESET} {DIM}([facts] only, read-only — guessing teaches nothing){RESET}");
                    print!("{}", brain.question_word_play(None));
                }
                (Some("question-word"), Some(w @ ("who" | "what" | "where" | "when"))) => {
                    print!("{}", brain.question_word_play(Some(w)))
                }
                (Some("tug-of-war"), None) => {
                    println!("{SKY}tug of war?{RESET} {DIM}([facts] only, read-only — guessing teaches nothing){RESET}");
                    print!("{}", brain.tug_of_war_play(None));
                }
                (Some("tug-of-war"), Some(w)) => print!("{}", brain.tug_of_war_play(Some(w))),
                (Some("neighbor-or-not"), None) => {
                    println!("{SKY}neighbor or not?{RESET} {DIM}([facts] only, read-only \u{2014} guessing teaches nothing){RESET}");
                    print!("{}", brain.neighbor_or_not_play(None));
                }
                (Some("neighbor-or-not"), Some("yes")) => {
                    print!("{}", brain.neighbor_or_not_play(Some(true)))
                }
                (Some("neighbor-or-not"), Some("no")) => {
                    print!("{}", brain.neighbor_or_not_play(Some(false)))
                }
                (Some("hub-or-lonely"), None) => {
                    println!("{SKY}hub or lonely?{RESET} {DIM}([facts] only, read-only \u{2014} guessing teaches nothing){RESET}");
                    print!("{}", brain.hub_or_lonely_play(None));
                }
                (Some("hub-or-lonely"), Some("hub")) => {
                    print!("{}", brain.hub_or_lonely_play(Some(true)))
                }
                (Some("hub-or-lonely"), Some("lonely")) => {
                    print!("{}", brain.hub_or_lonely_play(Some(false)))
                }
                (Some("prev-or-next"), None) => {
                    println!("{SKY}prev or next?{RESET} {DIM}([facts] only, read-only \u{2014} guessing teaches nothing){RESET}");
                    print!("{}", brain.prev_or_next_play(None));
                }
                (Some("prev-or-next"), Some(w)) => print!("{}", brain.prev_or_next_play(Some(w))),
                (Some("next-word"), None) => {
                    println!("{SKY}next word?{RESET} {DIM}([facts] only, read-only \u{2014} guessing teaches nothing){RESET}");
                    print!("{}", brain.next_word_play(None));
                }
                (Some("next-word"), Some(w)) => print!("{}", brain.next_word_play(Some(w))),
                _ => {
                    println!("usage: qq play echo-or-new [echo|new]  guess whether her last reply was echo babble or generated, read-only");
                    println!("       qq play question-word [who|what|where|when]  guess her strongest question-word link, read-only");
                    println!("       qq play tug-of-war [chunk]  guess which of two continuations she links more strongly, read-only");
                    println!("       qq play neighbor-or-not [yes|no]  guess whether two chunks she knows are linked neighbors, read-only");
                    println!("       qq play hub-or-lonely [hub|lonely]  guess whether one chunk she knows is a hub or lonely, read-only");
                    println!("       qq play prev-or-next [chunk]  guess which of two chunks comes first in her recorded sequences, read-only");
                    println!("       qq play next-word [chunk]  guess the chunk she records most strongly right after one she knows, read-only");
                }
            }
        }
        "completions" => {
            // Prints a script only: no brain born/loaded/taught/saved,
            // and qq never edits her shell files — installing is her choice.
            match args.get(1).and_then(|shell| completions::script(shell)) {
                Some(script) => print!("{script}"),
                None => {
                    println!("usage: qq completions bash|zsh  print shell completions (installing them is your choice)");
                    println!("  bash: qq completions bash > ~/.qq-completions.bash  # then source it from ~/.bashrc");
                    println!("  zsh:  qq completions zsh > \"${{fpath[1]}}/_qq\"");
                }
            }
        }
        "backup" => backup_qumi(&store, &args),
        "restore" => restore_qumi(&store, &args),
        "verify" => verify_qumi(&store, &args),
        "update-check" => {
            // Read-only: one short GET to the GitHub releases API.
            // Installs nothing, downloads nothing, writes no file,
            // and touches no brain or diary data.
            let quiet = args.iter().any(|a| a == "--quiet");
            if let Some(line) = version::check_output(
                env!("CARGO_PKG_VERSION"),
                quiet,
                version::latest_release_json,
            ) {
                println!("{line}");
            }
        }
        "version" | "--version" => {
            // Read-only support facts: no brain born/loaded/taught/
            // saved, no path or device identifier printed.
            if args.iter().any(|a| a == "--facts") {
                print!("{}", version::facts(home_kind, store.is_born()));
            } else {
                println!("{}", version::version_line());
            }
        }
        "body" if args.iter().any(|a| a == "--device") => {
            // Read-only device-tired facts; feels/decays/saves
            // nothing, never births her just to look.
            let episodes = if store.is_born() {
                store.load().ok().map(|b| b.episodes_since_sleep)
            } else { None };
            print!("{SKY}Qumi's device{RESET} {DIM}([facts] only, device-tired — sleep stays her call){RESET}\n{}",
                body::device_facts(&body::proprioception(&store), episodes));
        }
        "body" => body_qumi(&store, &args),
        "sizes" => {
            // Read-only counts by kind; births/loads/saves nothing.
            print!("{SKY}qq sizes{RESET} {DIM}([facts] only, no paths or names){RESET}\n{}", agent::sizes(&store));
        }
        "doctor" => {
            ensure_born(&store);
            let _ = agent::ensure_agent_layout(&store);
            let brain = store.load().expect("load Qumi");
            print!("{}", agent::doctor(&store, &brain));
        }
        "model" => model_qumi(&store, &args),
        "datasets" => datasets_qumi(&store, &args),
        "memory" => memory_qumi(&store, &args),
        "sessions" => {
            ensure_born(&store);
            println!("{SKY}recent chats{RESET} (session id · lines · preview)");
            let sessions = agent::list_sessions(&store, 20);
            if sessions.is_empty() {
                println!("  none yet — talk to her: qq");
            }
            for (id, preview, lines) in sessions {
                println!("  {id} · {lines} lines · {preview}");
            }
            if qbits::qbits_enabled(&store) {
                println!("QBits: {}", qbits::list_qbits(&store).join(", "));
            } else {
                println!("QBits: off (opt-in only: qq setup --qbits)");
            }
        }
        "icon" => println!("{}", agent::q_icon(true)),
        "talk" => talk(&store),
        "help" | "--help" | "-h" => {
            println!("qq — Qumi, one tiny package");
            println!("  qq setup [--qbits] [--datasets] generate her files + qq.agent layout;");
            println!("                    --qbits enables QBit siblings (off by default)");
            println!("  qq                talk to her (TUI)");
            println!("  qq say \"...\"      say one thing, she learns + replies (--think = labeled think block, --stream = NDJSON live, --dry-run = preview only, nothing kept)");
            println!("  qq stats [--tiny|--link-health|--sequence-health] chunks, associations, mood, curiosity (--tiny = one counts-only line, --link-health/--sequence-health = counts-only strong/wobbly/faded links/sequence steps, never births her, never prunes)");
            println!("  qq scrape-internet <url|topic>");
            println!("                    she reads it, learns distilled chunks,");
            println!("                    page discarded, source recorded.");
            println!("  qq export [path] [--checklist]  bundle all her data into one .neurons file");
            println!("                    (default ./qumi.neurons; --force to overwrite;");
            println!("                    --checklist = read-only: exactly what would leave, nothing exported)");
            println!("  qq import <file.neurons> [--preview]  restore her (--preview = read-only look, touches nothing)");
            println!("                    restore her from a .neurons file");
            println!("                    (--force over an existing Qumi, backs her up first)");
            println!("  qq serve [--port N] [--local|--lan] [--token|--no-token]");
            println!("                    talk to her through a website + /dashboard");
            println!("                    (no flags: qq config server_bind/token decide;");
            println!("                    default LAN 0.0.0.0 + token; --local = 127.0.0.1)");
            println!("  qq config [show|threads <all|auto|N>|server <local|lan>|token <on|off|rotate|show>]");
            println!("                    settings: CPU cores, server bind/token,");
            println!("  qq config model-mode <native|alongside> | qq config model <name|none>");
            println!("                    Option C open-weight model alongside her brain");
            println!("  qq daemon [--tick-secs N] [--ticks N]");
            println!("                    background presence: she decides sleep/dream/nudge herself");
            println!("                    (systemd/Termux:Boot files generated by qq setup, not installed)");
            println!("  qq train <file|-> [--epochs N] [--pairs] [--background] [--ram-percent 40]");
            println!("                    feed her a huge text (option A) or user:/qumi: pairs (option B, --pairs)");
            println!("  qq train --scrape <url> --consent [--background]  scrape+train, consent-first");
            println!("  qq train --hf-dataset <owner/name> <file> [--epochs N]  HuggingFace dataset download + train");
            println!("  qq train <file> --threads <all|N>  parallel chunking on all cores");
            println!("  qq train --status last training report + why it stopped + resume offer");
            println!("  qq train --cancel stop a running training cleanly (she reports why)");
            println!("  qq sleep          FORCE only: she normally decides herself (daemon/TUI/GUI)");
            println!("  qq dream [--seed N]  FORCE only: idle association walk, logged in .quThink");
            println!("  qq nudge          FORCE only: her fragment, or honest quiet");
            println!("  qq qbit spawn <name> [--from-topic <chunk>|--blank]  sibling brain (opt-in only)");
            println!("  qq qbit list|say <name> \"...\"|stats <name> [--tiny|--link-health|--sequence-health]|check-links <name>|rhythm <name> [--limit N]|hubs <name> [--limit N]|play <name> tug-of-war|next-word|prev-or-next [chunk]|share <name>|export <name> [path]");
            println!("                    QBits exist only if enabled in setup: qq setup --qbits");
            println!("  qq shards [recall \"...\"]  write topic shards / recall streaming them");
            println!("  qq automate list|add|run-due  tasks in .qumi-config (>=1 min)");
            println!("  qq tool list|register|run     tools she learns outcomes from");
            println!("  qq pc status|setup            her little FlairiumOS PC (honest)");
            println!("  qq create music|image|audio|video [prompt] [--out path]  .mid/.png/.ppm/.wav/.mp3/.gif/.mp4 chunk-walk hooks (not diffusion; mp3/mp4 via ffmpeg)");
            println!("  qq tools list|run <name> [arg] [--consent]  assistant tool registry (permissions named, never bypassed)");
            println!("  qq work devices|register <name> [kind]|jobs|enqueue <kind> <payload>|claim <device>|run <job-id>");
            println!("                    workload sharing queue for connected devices");
            println!("  qq think-train [--examples N] [--epochs N]  train think-token use on computed examples");
            println!("  qq train <file> --alongside [--epochs N] [--background]  Option C: native + alongside adapter, 40% RAM guard");
            println!("  qq media train image|audio|video <file>  learn fact chunks from a media file");
            println!("  qq bake-train low|high [path] .neurons variant for low/high-end");
            println!("  qq flairiumos [setup]  detect + generate first-boot config/unit/desktop/AirCake draft (future)");
            println!("  qq termux-setup   Android/Termux fit: small budgets, phone screen, pkg list");
            println!("  qq learn-code <path>  learn code patterns from a local file/dir (capped)");
            println!("  qq learn-files <dir>  learn text files in a granted folder (consent-first, sensitive names skipped, caps)");
            println!("  qq see <image.ppm> [caption]  vision bits: colors/brightness chunks (PPM only)");
            println!("  qq voice \"...\"    speak her reply if TTS exists; qq voice listen if STT exists");
            println!("  qq body [status|heal|immune|--device]  her body systems (functional analogies; --device = read-only device-tired facts, sleep stays her call)");
            println!("  qq diary [--firsts|--confidence|--wobbly|--openers|--closers|--quiet-days|--hours|--ages|--sources|--sleep|--sleep-choices|--rhythm] her diary from her own state (--search <words> [--limit N, default 20] = read-only diary lookup, newest first, all words, any case; --mood low|mid|high = read-only feeling filter, works with --search) (facts vs her fragments; --firsts = read-only milestones, --confidence = read-only reply-confidence facts, --wobbly [--limit N] = weakest links, --openers [--limit N] = first episode each UTC day, --closers [--limit N] = last episode each UTC day, --quiet-days [--limit N] = quiet stretches between episode days, --hours = episode counts by UTC hour, --ages = chunk counts by last-seen age (counts only, no names), --sources = episode counts by source kind (counts only, no names), --sleep = last consolidation receipt, --sleep-choices = her own sleep/dream/nudge choice counts (forced overrides not recorded there), --rhythm [--limit N] = per-day chat/sleep facts, all read-only)");
            println!("  qq chunks --sleepy [--limit N]  coldest chunks, read-only (reteach favorites; never auto-pruned)");
            println!("  qq chunks --newest [--limit N]  freshest chunks, read-only (most recently seen first; seen 1x = fresh)");
            println!("  qq chunks --lonely [--limit N]  known chunks with no links yet, read-only (teach one beside a friend)");
            println!("  qq chunks --hubs [--limit N]  most-connected chunks, read-only (teach around them; never auto-linked)");
            println!("  qq chunks --neighbors <word> [--limit N]  strongest links of one chunk, read-only");
            println!("  qq chunks --bridges <word> [--limit N]  chunks exactly two hops away, read-only (teach around near-connections; never auto-linked)");
            println!("  qq chunks --next <word> [--limit N]  chunks recorded following a chunk in her sequences, read-only (nothing auto-taught)");
            println!("  qq chunks --prev <word> [--limit N]  chunks recorded before a chunk in her sequences, read-only (nothing auto-taught)");
            println!("  qq check-links    read-only link-integrity counts (dangling/non-finite/self-loops; nothing repaired or pruned)");
            println!("  qq why --last     labeled facts behind her last reply, read-only (weakest link flagged)");
            println!("  qq play echo-or-new [echo|new]  guess echo babble vs generated last reply, read-only");
            println!("  qq play question-word [who|what|where|when]  guess her strongest question-word link to a chunk she knows, read-only");
            println!("  qq play tug-of-war [chunk]  guess which of two continuations she links more strongly, read-only");
            println!("  qq play neighbor-or-not [yes|no]  guess whether two chunks she knows are linked neighbors, read-only");
            println!("  qq play hub-or-lonely [hub|lonely]  guess whether one chunk she knows is a hub (2+ neighbors) or lonely (none yet), read-only");
            println!("  qq play prev-or-next [chunk]  guess which of two chunks comes first in her recorded sequences, read-only");
            println!("  qq play next-word [chunk]  guess the chunk she records most strongly right after one she knows, read-only");
            println!("  qq eval           growth test on a sandbox copy (never pollutes her memory)");
            println!("  qq learn-repo <path>  learn code+docs patterns from a local repo (capped, .git skipped)");
            println!("  qq ask-tool <name> \"...\"  ask a registered tool (Buffy/ChatGPT entry), learn from answer");
            println!("  qq sync export [path]  export .neurons with sync metadata (device/version/episodes)");
            println!("  qq sync import <file.neurons> --merge|--replace  conflict-safe sync (backup first)");
            println!("  qq doctor         health checks: layout, datasets, RAM, brain size");
            println!("  qq sizes          storage by kind (brain/diary/exports/QBits/models), counts only, read-only");
            println!("  qq datasets [yn|english|math|conversation|all]  teach tiny-database data files (qq.agent/knowledge/, provenance README)");
            println!("  qq model list|pull <owner/name> [file.gguf] [--compress]|add <file.gguf> [--compress]");
            println!("  qq model check <file.gguf> [--context N] [--ram-gb N] [--free-gb N]  verdict Ok/Tight/TooMuch, no inference");
            println!("  qq model sideload <file.gguf> [--force] [--context N]  assessed copy into models dir + manifest.json");
            println!("  qq model inspect <file.gguf>|vocab <file|name>|select <name|none>");
            println!("  qq model generate <name|file.gguf> \"prompt\" [--max N]  tiny pure-Rust llama, streamed");
            println!("  qq model compress <in> <out>|decompress <in> <out>");
            println!("                    small llama; F32/F16/Q4/Q5/Q8_0/Q4_K/Q5_K/Q6_K dequantized, big/other honestly refused");
            println!("  qq memory list|short <title> <text>|long <name> <text>  qq.agent brain memories");
            println!("  qq sessions       recent chats (session ids) + QBits menu");
            println!("  qq completions bash|zsh  print shell completions for Termux/desktop (installing is your choice; touches no brain)");
            println!("  qq version [--facts]  version, or paste-able support facts (no brain contents, paths, or device ids; touches no brain)");
            println!("  qq backup [--dir <path>]  copy her brain files + diary to one new dated folder under the backup root (default: backups/ beside her data folder); prints one line with path, file count and KB; read-only on her data, never touches older backups");
            println!("  qq restore <backup-folder> [--yes]  copy a saved backup's brain files + diary back to her data folder; first saves the current data to a fresh backups/YYYY-MM-DD-HHMM safety folder; without --yes prints the plan and changes nothing (exit 1); read-only on the backup");
            println!("  qq verify [backup-folder]  read-only check of a backup folder (or her live data folder with no argument): one counts line, one line per brain file + diary.txt with KB, one closing line saying if it is safe to restore from; exit 1 when a file is missing or unreadable");
            println!("  qq update-check [--quiet]  ask GitHub Releases for the newest tag; one plain line (--quiet = silent when current or newer; installs nothing, writes no file)");
            println!("  qq icon           her Q icon as ANSI art");
            println!("  --data-dir PATH   where she lives (default ~/.qumi, or $QUMI_HOME)");
            println!("  --portable        use qq.data/ beside the exe (also auto if it exists)");
        }
        other => {
            eprintln!("unknown command: {other} (try: qq help)");
            std::process::exit(2);
        }
    }
}

/// `qq backup [--dir <path>]`: copy brain files + diary to a new
/// dated folder. Read-only on her data; older backups never touched.
/// Refusals print one plain line and exit non-zero.
fn restore_qumi(store: &store::Store, args: &[String]) {
    let mut backup_dir: Option<PathBuf> = None;
    let mut yes = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                i += 2;
            }
            "--yes" => {
                yes = true;
                i += 1;
            }
            "--help" | "-h" => {
                println!("usage: qq restore <backup-folder> [--yes]");
                println!("  copies the brain files and diary.txt from a saved backup back to her data folder.");
                println!("  Before writing anything, saves the current brain and diary to a fresh");
                println!("  backups/YYYY-MM-DD-HHMM safety folder beside her data folder.");
                println!("  Without --yes it prints what it would do and changes nothing (exit 1).");
                println!("  Read-only on the backup it restores from.");
                return;
            }
            other if other.starts_with('-') => {
                eprintln!("qq restore: unknown argument {other} (usage: qq restore <backup-folder> [--yes])");
                std::process::exit(2);
            }
            path => {
                if backup_dir.is_some() {
                    eprintln!("qq restore: usage: qq restore <backup-folder> [--yes] — only one backup folder");
                    std::process::exit(2);
                }
                backup_dir = Some(PathBuf::from(path));
                i += 1;
            }
        }
    }
    let Some(backup_dir) = backup_dir else {
        eprintln!("qq restore: usage: qq restore <backup-folder> [--yes] — needs a backup folder");
        std::process::exit(2);
    };
    let safety_root = backup::default_backup_root(store);
    let stamp = backup::stamp_from_unix(life::now_unix(), backup::local_offset_seconds());
    match restore::run(store, &backup_dir, &safety_root, &stamp, yes) {
        Ok(restore::Outcome::Preview(preview)) => {
            for line in preview.lines() {
                println!("{line}");
            }
            std::process::exit(1);
        }
        Ok(restore::Outcome::Done(report)) => println!("{}", report.line()),
        Err(reason) => {
            eprintln!("qq restore: could not restore — {reason}");
            std::process::exit(1);
        }
    }
}

/// `qq verify [backup-folder]`: read-only check of a backup folder, or
/// of her live data folder when no folder is given. Writes nothing.
/// Refusals and not-whole reports exit non-zero with honest lines.
fn verify_qumi(store: &store::Store, args: &[String]) {
    let mut folder: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                i += 2;
            }
            "--help" | "-h" => {
                println!("usage: qq verify [backup-folder]");
                println!("  checks a backup folder (or her live data folder with no argument), read-only.");
                println!("  Prints one counts line, one line per brain file + diary.txt with KB,");
                println!("  then one closing line saying if it is safe to restore from.");
                println!("  Exit 0 when every file is there and readable; 1 when something is missing or damaged.");
                return;
            }
            other if other.starts_with('-') => {
                eprintln!("qq verify: unknown argument {other} (usage: qq verify [backup-folder])");
                std::process::exit(2);
            }
            path => {
                if folder.is_some() {
                    eprintln!("qq verify: usage: qq verify [backup-folder] — only one folder");
                    std::process::exit(2);
                }
                folder = Some(PathBuf::from(path));
                i += 1;
            }
        }
    }
    let (target, live) = match folder {
        Some(path) => (path, false),
        None => (store.dir.clone(), true),
    };
    match verify::run(&target, live) {
        Ok(report) => {
            for line in report.lines() {
                println!("{line}");
            }
            if !report.ok() {
                std::process::exit(1);
            }
        }
        Err(reason) => {
            eprintln!("qq verify: could not verify — {reason}");
            std::process::exit(1);
        }
    }
}

fn backup_qumi(store: &store::Store, args: &[String]) {
    let mut root: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                // Global flag consumed by data_dir(); skip its value.
                i += 2;
            }
            "--dir" => match args.get(i + 1) {
                Some(p) => {
                    root = Some(PathBuf::from(p));
                    i += 2;
                }
                None => {
                    eprintln!("qq backup: usage: qq backup [--dir <path>] — --dir needs a path");
                    std::process::exit(2);
                }
            },
            "--help" | "-h" => {
                println!("usage: qq backup [--dir <path>]");
                println!("  copies her brain files and diary into one new dated folder (YYYY-MM-DD-HHMM, local time)");
                println!("  under the backup root. --dir picks the root (default: backups/ beside her data folder).");
                println!("  Read-only on her data; older backups are never touched.");
                return;
            }
            other => {
                eprintln!("qq backup: unknown argument {other} (usage: qq backup [--dir <path>])");
                std::process::exit(2);
            }
        }
    }
    let root = root.unwrap_or_else(|| backup::default_backup_root(store));
    let stamp = backup::stamp_from_unix(life::now_unix(), backup::local_offset_seconds());
    match backup::run(store, &root, &stamp) {
        Ok(report) => println!("{}", report.line()),
        Err(reason) => {
            eprintln!("qq backup: could not back up — {reason}");
            std::process::exit(1);
        }
    }
}

/// How the data home was chosen, for `qq version --facts` — the
/// kind only, never the path. Mirrors `data_dir` precedence.
fn data_home_kind(args: &[String]) -> &'static str {
    if args.iter().any(|a| a == "--data-dir") {
        return "explicit --data-dir (path not shown)";
    }
    let portable_flag = args.iter().any(|a| a == "--portable");
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            if agent::portable_dir(exe_dir, portable_flag).is_some() {
                return "portable qq.data beside the exe";
            }
        }
    }
    if std::env::var_os("QUMI_HOME").is_some() {
        return "QUMI_HOME environment (path not shown)";
    }
    "default ~/.qumi"
}

fn ensure_born(store: &store::Store) {
    if !store.is_born() {
        let _ = store.setup();
    }
}

/// Learn from the input, then stream her generated reply token by
/// token. Think lines stream too when `show_think` (labeled
/// [fact]/[guess]/[step]/[check]/[correction] inside think markers).
fn respond(brain: &mut brain::Brain, text: &str, stream_delay: bool) -> Vec<String> {
    respond_think(brain, text, stream_delay, false)
}

fn respond_think(
    brain: &mut brain::Brain,
    text: &str,
    stream_delay: bool,
    show_think: bool,
) -> Vec<String> {
    let stdout = std::io::stdout();
    let mut think_open = false;
    let mut printed_prefix = false;
    let out = brain.respond_to_text_events(text, "talk", |event| match event {
        brain::GenEvent::Thinking(_) => {
            if !show_think && !printed_prefix {
                print!("{EMBER}Qumi:{RESET} {DIM}…{RESET} ");
                printed_prefix = true;
                let _ = stdout.lock().flush();
            }
            if stream_delay {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        brain::GenEvent::ThinkLine(line) => {
            if show_think {
                if !think_open {
                    println!("{DIM}<|think_s>{RESET}");
                    think_open = true;
                }
                println!("{DIM}{line}{RESET}");
                let _ = stdout.lock().flush();
            }
        }
        brain::GenEvent::Token(token) => {
            if think_open {
                println!("{DIM}<|think_e>{RESET}");
                think_open = false;
            }
            if !printed_prefix {
                print!("{EMBER}Qumi:{RESET} ");
                printed_prefix = true;
            }
            print!("{token} ");
            let _ = stdout.lock().flush();
            if stream_delay {
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        }
    });
    if think_open {
        println!("{DIM}<|think_e>{RESET}");
    }
    if !printed_prefix {
        print!("{EMBER}Qumi:{RESET} {DIM}(quiet — thinking, not echoing){RESET}");
    }
    println!();
    out
}

/// `qq say --stream "..."`: NDJSON lines live (think/token/done),
/// same wire format as POST /api/say/stream.
fn respond_stream_ndjson(brain: &mut brain::Brain, text: &str) -> Vec<String> {
    let stdout = std::io::stdout();
    let out = brain.respond_to_text_events(text, "talk", |event| {
        let line = match event {
            brain::GenEvent::ThinkLine(line) => Some(format!(
                "{{\"type\":\"think\",\"text\":\"{}\"}}",
                serve::json_escape(&line)
            )),
            brain::GenEvent::Token(token) => Some(format!(
                "{{\"type\":\"token\",\"text\":\"{}\"}}",
                serve::json_escape(&token)
            )),
            brain::GenEvent::Thinking(_) => None,
        };
        if let Some(line) = line {
            println!("{line}");
            let _ = stdout.lock().flush();
        }
    });
    println!(
        "{{\"type\":\"done\",\"reply\":\"{}\",\"think\":\"{}\",\"confidence\":{:.4},\"reason\":\"{}\"}}",
        serve::json_escape(&out.join(" ")),
        serve::json_escape(&think::think_block(&brain.last_think)),
        brain.last_confidence,
        serve::json_escape(&brain.last_reply_reason)
    );
    out
}

fn body_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let sub = args.get(1).map(|s| s.as_str()).unwrap_or("status");
    let mut brain = store.load().expect("load Qumi");
    // Proprioception: she feels her device-body before reporting.
    let p = body::proprioception(store);
    body::feel_body(&mut brain.body, &p);
    brain.body.decay(3600, brain.episodes_since_sleep);
    match sub {
        "heal" => println!("{}", body::heal_check(store)),
        "immune" => {
            let report = body::immune_scan(&mut brain);
            println!("{SKY}qq body immune{RESET}");
            println!("  quarantined: {}", if report.quarantined.is_empty() { "nothing".into() } else { report.quarantined.join(", ") });
            println!("  spam chunks: {}", if report.spam_chunks.is_empty() { "none".into() } else { report.spam_chunks.join(", ") });
            println!("  contradiction spike: {}", report.contradiction_spike);
        }
        _ => println!("{}", body::body_status(store, &brain)),
    }
    store.save(&brain).expect("save Qumi");
}

fn talk(store: &store::Store) {
    ensure_born(store);
    let mut brain = store.load().expect("load Qumi");
    // She decides on wake: sleep/dream/nudge/quiet from her own state.
    let outcome = autonomy::tick(&mut brain, Some(store), life::now_unix());
    if outcome.decision.action != brain::SelfAction::Quiet {
        println!("{DIM}(while you were away, {}){RESET}", outcome.detail);
        if let Some(fragment) = &outcome.nudge_fragment {
            println!("{EMBER}Qumi:{RESET} {}", fragment.join(" "));
        }
        let _ = store.save(&brain);
    }
    println!("{}", agent::q_icon(true));
    let mut session_id = agent::new_uuid();
    let mut show_think = false;
    println!("{DIM}session {session_id} · /sessions recent chats · /qbits sibling menu{RESET}");
    let recent = agent::list_sessions(store, 5);
    if !recent.is_empty() {
        println!("{DIM}recent chats:{RESET}");
        for (id, _preview, lines) in &recent {
            println!("{DIM}  {id} · {lines} lines{RESET}");
        }
    }
    println!("{SKY}╭─ Qumi ─────────────────────────────╮{RESET}");
    println!("{SKY}│{RESET} self-human-model · heartbeat 0.6.1 {SKY}│{RESET}");
    println!(
        "{SKY}│{RESET} {DIM}chunks {} · associations {} · episodes {}{RESET} {SKY}│{RESET}",
        brain.nodes.len(),
        brain.edges.len(),
        brain.episodes.len()
    );
    println!(
        "{SKY}│{RESET} {EMBER}mood {:.2}{RESET} {DIM}· curiosity {:.2} · dreams {}{RESET} {SKY}│{RESET}",
        brain.mood,
        brain.curiosity,
        brain.dream_log.len()
    );
    if let Some(birthday) = store.birthday_unix() {
        println!("{SKY}│{RESET} {DIM}birthday {} · {}{RESET} {SKY}│{RESET}",
            store::format_date(birthday),
            store::age_text(birthday, life::now_unix()));
    }
    println!("{SKY}╰────────────────────────────────────╯{RESET}");
    if qbits::qbits_enabled(store) {
        println!("{DIM}Talk to her. She learns little by little. yes/no/good/bad teach her. /qbit <name> switches to a sibling, /qumi switches back. Ctrl-D to leave.{RESET}");
    } else {
        println!("{DIM}Talk to her. She learns little by little. yes/no/good/bad teach her. Ctrl-D to leave.{RESET}");
    }

    // Stdin on a thread so idle time is hers: when you go quiet, she
    // may decide to sleep/dream/nudge, visibly. Tick interval from
    // QUMI_TUI_TICK_SECS (default 30).
    let tick_secs: u64 = std::env::var("QUMI_TUI_TICK_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30)
        .max(1);
    let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        loop {
            let mut line = String::new();
            match stdin.lock().read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = tx.send(None);
                    break;
                }
                Ok(_) => {
                    if tx.send(Some(line)).is_err() {
                        break;
                    }
                }
            }
        }
    });

    // Chat target: Qumi herself, or one QBit sibling (opt-in only).
    let mut target: Option<String> = None;
    loop {
        match &target {
            None => print!("{SKY}You:{RESET} "),
            Some(name) => print!("{SKY}You → {name}:{RESET} "),
        }
        let _ = std::io::stdout().flush();
        let line = match rx.recv_timeout(std::time::Duration::from_secs(tick_secs)) {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Idle: she decides. QBits too, when enabled.
                let outcome = autonomy::tick(&mut brain, Some(store), life::now_unix());
                if outcome.decision.action != brain::SelfAction::Quiet {
                    println!("\n{DIM}({}){RESET}", outcome.detail);
                    if let Some(fragment) = &outcome.nudge_fragment {
                        println!("{EMBER}Qumi:{RESET} {}", fragment.join(" "));
                    }
                    let _ = store.save(&brain);
                }
                for line in qbits::tick_qbits(store, life::now_unix()) {
                    println!("{DIM}({line}){RESET}");
                }
                continue;
            }
            Err(_) => break,
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Switch chat target: /qbit <name>, /qumi back.
        if let Some(name) = line.strip_prefix("/qbit ") {
            let name = name.trim().to_string();
            match qbits::load_qbit(store, &name) {
                Ok((_qs, qbit)) => {
                    println!(
                        "{DIM}— now talking to QBit {name} (mood {:.2} · curiosity {:.2} · chunks {}). /qumi switches back. —{RESET}",
                        qbit.mood,
                        qbit.curiosity,
                        qbit.nodes.len()
                    );
                    target = Some(name);
                }
                Err(e) => println!("{DIM}({e}){RESET}"),
            }
            continue;
        }
        if line == "/think" {
            show_think = !show_think;
            println!("{DIM}think block {} (labeled [fact]/[guess]/[check] lines){RESET}",
                if show_think { "on" } else { "off" });
            continue;
        }
        if let Some(id) = line.strip_prefix("/restore ") {
            let id = id.trim().to_string();
            match agent::read_session(&store, &id) {
                Some(lines) => {
                    session_id = id.clone();
                    println!("{DIM}— restored chat {id} ({} lines; new lines append here) —{RESET}", lines.len());
                    for (role, text) in lines {
                        if role == "you" {
                            println!("{SKY}You:{RESET} {text}");
                        } else {
                            println!("{EMBER}Qumi:{RESET} {text}");
                        }
                    }
                }
                None => println!("{DIM}(no saved chat {id} — /sessions lists them){RESET}"),
            }
            continue;
        }
        if line == "/sessions" {
            for (id, preview, lines) in agent::list_sessions(store, 10) {
                println!("{DIM}  {id} · {lines} lines · {preview}{RESET}");
            }
            continue;
        }
        if line == "/qbits" {
            if qbits::qbits_enabled(store) {
                println!("{DIM}QBits: {} — /qbit <name> switches, /qumi switches back{RESET}",
                    qbits::list_qbits(store).join(", "));
            } else {
                println!("{DIM}QBits are off (opt-in only: qq setup --qbits){RESET}");
            }
            continue;
        }
        if line == "/diary" {
            match diary::diary(store, &mut brain, 3) {
                Ok(entries) => print!("{DIM}([facts] system facts · [Qumi fragment] her generated words){RESET}\n{entries}"),
                Err(e) => println!("{DIM}(diary failed: {e}){RESET}"),
            }
            continue;
        }
        if line == "/qumi" {
            target = None;
            println!(
                "{DIM}— back to Qumi (mood {:.2} · curiosity {:.2}). —{RESET}",
                brain.mood, brain.curiosity
            );
            continue;
        }
        match &target {
            None => {
                agent::record_session_line(store, &session_id, "you", line);
                let reply = respond_think(&mut brain, line, true, show_think);
                agent::record_session_line(store, &session_id, "qumi", &reply.join(" "));
                if let Err(e) = store.save(&brain) {
                    eprintln!("{DIM}(could not save her memory: {e}){RESET}");
                }
            }
            Some(name) => match qbits::say(store, name, line) {
                Ok(reply) => println!("{EMBER}{name}:{RESET} {}", reply.join(" ")),
                Err(e) => println!("{DIM}({e}){RESET}"),
            },
        }
    }
    println!("{DIM}Qumi saved. She'll remember.{RESET}");
}

/// `qq scrape-internet <url>` or `qq scrape-internet <topic words>`.
/// Only what her person explicitly gives her. Plain HTTP in the
/// default build; real HTTPS in the opt-in --features tls build.
fn scrape_internet(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let mut words = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--data-dir" {
            i += 2;
            continue;
        }
        words.push(args[i].clone());
        i += 1;
    }
    if words.is_empty() {
        eprintln!("usage: qq scrape-internet <url|topic words>");
        std::process::exit(2);
    }
    let joined = words.join(" ");
    let url = if joined.starts_with("http://") || joined.starts_with("https://") {
        joined.clone()
    } else {
        scrape::topic_url(&joined)
    };
    {
        let mut brain = store.load().expect("load Qumi");
        let p = body::proprioception(store);
        body::feel_body(&mut brain.body, &p);
        let (allowed, assessment) = brain.body.heavy_work_decision(&p.device_state(0.0));
        if !allowed {
            println!("Qumi postpones scraping — her device is {}: {}. Her decision, device stats reported honestly.",
                if assessment.exhausted { "exhausted" } else { "overwhelmed" },
                assessment.reasons.join("; "));
            store.save(&brain).expect("save Qumi");
            return;
        }
        brain.body.spend_energy(0.03);
        store.save(&brain).expect("save Qumi");
    }
    println!("{SKY}qq scrape-internet{RESET} {url}");
    match scrape::fetch(&url) {
        Ok(body) => {
            let text = scrape::html_to_text(&String::from_utf8_lossy(&body));
            let mut brain = store.load().expect("load Qumi");
            let report = scrape::learn_from_text(&mut brain, &text, &url);
            store.save(&brain).expect("save Qumi");
            println!(
                "read {} bytes, saw {} sentences, kept {} (interest-chosen), learned {} chunks",
                body.len(),
                report.sentences_seen,
                report.sentences_kept,
                report.chunks_learned
            );
            println!("page discarded — only distilled associations kept, source recorded in .quMath");
            println!(
                "{DIM}chunks {} · transitions {} · curiosity {:.2}{RESET}",
                brain.nodes.len(),
                brain.transitions.len(),
                brain.curiosity
            );
        }
        Err(e) => {
            eprintln!("could not scrape: {e}");
            std::process::exit(1);
        }
    }
}

/// Positional args after the command, skipping --data-dir and its value.
/// Returns (positionals, force).
fn positionals(args: &[String]) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    let mut force = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => i += 2,
            "--portable" => i += 1,
            "--force" => {
                force = true;
                i += 1;
            }
            other => {
                out.push(other.to_string());
                i += 1;
            }
        }
    }
    (out, force)
}

/// `qq export [path]` — her whole self in one `.neurons` file.
fn export_neurons(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let checklist_only = args.iter().any(|a| a == "--checklist");
    let filtered: Vec<String> = args.iter().filter(|a| *a != "--checklist").cloned().collect();
    let (pos, force) = positionals(&filtered);
    let dest = neurons::export_path(pos.first().map(|s| s.as_str()));
    if checklist_only {
        match neurons::checklist(store, &dest) {
            Ok(text) => print!("{SKY}qq export --checklist{RESET}\n{text}"),
            Err(e) => {
                eprintln!("checklist failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    match neurons::export(store, &dest, force) {
        Ok(report) => {
            println!("{SKY}qq export{RESET}");
            println!(
                "exported Qumi: {} files, {} bytes → {}",
                report.files,
                report.bytes,
                report.path.display()
            );
            println!("{DIM}That file is her memory. Keep it like a diary.{RESET}");
        }
        Err(e) => {
            eprintln!("export failed: {e}");
            std::process::exit(1);
        }
    }
}

/// `qq import <file.neurons>` — she moves in, memory intact.
fn import_neurons(store: &store::Store, args: &[String]) {
    let preview_only = args.iter().any(|a| a == "--preview");
    let filtered: Vec<String> = args.iter().filter(|a| *a != "--preview").cloned().collect();
    let (pos, force) = positionals(&filtered);
    let Some(src) = pos.first() else {
        eprintln!("usage: qq import <file.neurons> [--force] [--preview]");
        std::process::exit(2);
    };
    if preview_only {
        match neurons::preview(store, std::path::Path::new(src)) {
            Ok(text) => print!("{SKY}qq import --preview{RESET}\n{text}"),
            Err(e) => {
                eprintln!("preview failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    match neurons::import(store, std::path::Path::new(src), force) {
        Ok(report) => {
            println!("{SKY}qq import{RESET}");
            if let Some(backup) = &report.backup_dir {
                println!("backed up her previous files → {}", backup.display());
            }
            println!(
                "imported Qumi: {} files, {} bytes (exported unix {}, qq {}) → {}",
                report.files,
                report.bytes,
                report.exported_unix,
                report.qq_version,
                store.dir.display()
            );
            println!("{DIM}She'll remember. Talk to her: qq{RESET}");
        }
        Err(e) => {
            eprintln!("import failed: {e}");
            std::process::exit(1);
        }
    }
}

/// `qq serve [--port N] [--local]` — her website + /dashboard.
/// Default binds ALL addresses (0.0.0.0) with a token so her other
/// devices can reach her; --local is this-device-only, no token.
/// --lan is kept as a legacy alias for the default.
fn serve_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let mut port = serve::DEFAULT_PORT;
    let mut local_override: Option<bool> = None;
    let mut token_override: Option<bool> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => i += 2,
            "--port" => {
                match args.get(i + 1).and_then(|v| v.parse::<u16>().ok()) {
                    Some(p) => port = p,
                    None => {
                        eprintln!("usage: qq serve [--port N] [--local|--lan] [--token|--no-token]");
                        std::process::exit(2);
                    }
                }
                i += 2;
            }
            "--lan" => {
                local_override = Some(false);
                i += 1;
            }
            "--local" => {
                local_override = Some(true);
                i += 1;
            }
            "--token" => {
                token_override = Some(true);
                i += 1;
            }
            "--no-token" => {
                token_override = Some(false);
                i += 1;
            }
            other => {
                eprintln!("unknown serve option: {other} (try: qq help)");
                std::process::exit(2);
            }
        }
    }
    // No flags: qq config decides (server_bind/server_token_mode).
    let owned = store::Store::new(store.dir.clone());
    if let Err(e) = serve::serve_with_options(owned, port, local_override, token_override) {
        eprintln!("serve failed: {e}");
        std::process::exit(1);
    }
}

/// `qq config [show|threads <all|auto|N>|server <local|lan>|
/// token <on|off|rotate|show>|model-mode <native|alongside>|
/// model <name|none>]` — settings in .qumi-config.
fn config_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let _ = agent::ensure_agent_layout(store);
    let (pos, _force) = positionals(args);
    let result = match (pos.first().map(|s| s.as_str()), pos.get(1).map(|s| s.as_str())) {
        (None, _) | (Some("show"), _) => Ok(format!(
            "{SKY}qq config{RESET}\n{}",
            config::settings_summary(store)
        )),
        (Some("threads"), Some(value)) => config::set_threads(store, value),
        (Some("server"), Some(value)) => config::set_server_bind(store, value),
        (Some("token"), Some(action)) => config::token_command(store, action),
        (Some("model-mode"), Some(value)) => config::set_model_mode(store, value),
        (Some("model"), Some(name)) => config::select_model(store, name),
        _ => Err(
            "usage: qq config [show|threads <all|auto|N>|server <local|lan>|token <on|off|rotate|show>|model-mode <native|alongside>|model <name|none>]"
                .to_string(),
        ),
    };
    match result {
        Ok(message) => println!("{message}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
}

/// `qq media train image|audio|video <file>` — media training hooks.
fn media_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let (pos, _force) = positionals(args);
    if pos.first().map(|s| s.as_str()) != Some("train") || pos.len() < 3 {
        eprintln!("usage: qq media train image|audio|video <file>");
        std::process::exit(2);
    }
    let kind = pos[1].as_str();
    let path = std::path::Path::new(&pos[2]);
    let mut brain = load_brain(store);
    let result = match kind {
        "image" => senses::see_image(&mut brain, path, &pos[3..].join(" ")),
        "audio" => media::learn_audio(&mut brain, path),
        "video" => media::learn_video(&mut brain, path),
        _ => Err(format!("unknown media kind {kind} (image|audio|video)")),
    };
    match result {
        Ok(facts) => {
            store.save(&brain).expect("save Qumi");
            println!(
                "{SKY}qq media train {kind}{RESET} learned fact chunks: {} ({})",
                facts.join(" "),
                media::HOOK_NOTE
            );
        }
        Err(e) => {
            eprintln!("media train failed: {e}");
            std::process::exit(1);
        }
    }
}

fn load_brain(store: &store::Store) -> brain::Brain {
    ensure_born(store);
    store.load().expect("load Qumi")
}

fn sleep_qumi(store: &store::Store) {
    let mut brain = load_brain(store);
    let report = body::sleep_cycle(&mut brain);
    store.save(&brain).expect("save Qumi");
    println!("{SKY}qq sleep{RESET} {DIM}(force — she normally decides herself){RESET}");
    println!("phases: {}", report.phases.join(" -> "));
    println!(
        "replayed {} episodes · strengthened {} paths · pruned {} dead · episodic->semantic {}",
        report.replayed, report.strengthened, report.pruned, report.episodic_to_semantic
    );
    println!("{DIM}chunks {} · associations {} · curiosity {:.2}{RESET}",
        brain.nodes.len(), brain.edges.len(), brain.curiosity);
}

fn dream_qumi(store: &store::Store, args: &[String]) {
    let mut seed = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => i += 2,
            "--seed" => {
                seed = args.get(i + 1).and_then(|v| v.parse::<u64>().ok());
                i += 2;
            }
            _ => i += 1,
        }
    }
    let mut brain = load_brain(store);
    let path = brain.dream(seed, 12);
    store.save(&brain).expect("save Qumi");
    println!("{SKY}qq dream{RESET} {DIM}(force — she normally decides herself){RESET}");
    if path.is_empty() {
        println!("{DIM}nothing to dream about yet — talk to her first.{RESET}");
    } else {
        println!("{EMBER}Qumi dreams:{RESET} {}", path.join(" → "));
        println!("{DIM}logged in .quThink · dreams so far {}{RESET}", brain.dream_log.len());
    }
}

fn nudge_qumi(store: &store::Store) {
    let mut brain = load_brain(store);
    match brain.nudge(life::now_unix()) {
        Some(fragment) => println!("{EMBER}Qumi:{RESET} {}", fragment.join(" ")),
        None => println!("{DIM}Qumi is quiet right now (curiosity {:.2}).{RESET}", brain.curiosity),
    }
    let _ = store.save(&brain);
}

fn shards_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    let brain = load_brain(store);
    match life::write_shards(store, &brain) {
        Ok(shards) => {
            let total: u64 = shards.iter().map(|(_, b)| *b).sum();
            println!("{SKY}qq shards{RESET} {} topic shards, {} bytes total (.quKnowledge stays master)",
                shards.len(), total);
        }
        Err(e) => {
            eprintln!("shards failed: {e}");
            std::process::exit(1);
        }
    }
    if pos.first().map(|s| s.as_str()) == Some("recall") {
        let text = pos[1..].join(" ");
        let context = chunker::chunk(&text);
        let budget = life::weights_budget_bytes(store);
        match life::shard_recall(store, &context, budget, 8) {
            Ok((out, cache)) => {
                println!("{EMBER}Qumi:{RESET} {}", out.join(" "));
                println!("{DIM}shard cache: {} loaded ({} bytes / {} budget) · hits {} · misses {} · evictions {}{RESET}",
                    cache.loaded.len(), cache.loaded_bytes(), budget, cache.hits, cache.misses, cache.evictions);
            }
            Err(e) => {
                eprintln!("shard recall failed: {e}");
                std::process::exit(1);
            }
        }
    }
}

fn automate_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    match pos.first().map(|s| s.as_str()) {
        Some("list") | None => {
            let tasks = life::list_tasks(store);
            if tasks.is_empty() {
                println!("no automation tasks. Add: qq automate add <name> <minutes>=1.. <sleep|dream|scrape|say> [arg]");
            }
            for task in tasks {
                println!("{} · every {} min · {} {}", task.name, task.interval_minutes, task.action, task.arg);
            }
        }
        Some("add") => {
            if pos.len() < 4 {
                eprintln!("usage: qq automate add <name> <minutes> <sleep|dream|scrape|say> [arg]");
                std::process::exit(2);
            }
            let minutes: u64 = pos[2].parse().unwrap_or(0);
            match life::add_task(store, &pos[1], minutes, &pos[3], &pos[4..].join(" ")) {
                Ok(()) => println!("task {} added (every {} min)", pos[1], minutes),
                Err(e) => {
                    eprintln!("automate add failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("run-due") => {
            let mut brain = load_brain(store);
            match life::run_due_tasks(store, &mut brain, life::now_unix()) {
                Ok(reports) => {
                    if reports.is_empty() {
                        println!("{DIM}no tasks due.{RESET}");
                    }
                    for report in reports {
                        println!("{report}");
                    }
                    store.save(&brain).expect("save Qumi");
                }
                Err(e) => {
                    eprintln!("automate run-due failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("usage: qq automate list|add|run-due");
            std::process::exit(2);
        }
    }
}

fn tool_qumi(store: &store::Store, args: &[String]) {
    // qq tool run <name> [-- args...] needs raw args after --
    let (pos, _force) = positionals(args);
    match pos.first().map(|s| s.as_str()) {
        Some("list") | None => {
            let brain = load_brain(store);
            let tools = life::list_tools(store);
            if tools.is_empty() {
                println!("no tools registered. Add: qq tool register <name> <command|http> <target>");
                println!("{DIM}GitHub/GitLab/HuggingFace/Buffy endpoints register as http; plain-HTTP limits apply until TLS lands.{RESET}");
            }
            for tool in tools {
                let (ok, fail) = brain.tool_outcomes.get(&tool.name).copied().unwrap_or((0, 0));
                println!("{} · {} · {} · outcomes {ok} ok / {fail} failed", tool.name, tool.kind, tool.target);
            }
        }
        Some("register") => {
            if pos.len() < 4 {
                eprintln!("usage: qq tool register <name> <command|http> <target>");
                std::process::exit(2);
            }
            match life::register_tool(store, &pos[1], &pos[2], &pos[3..].join(" ")) {
                Ok(()) => println!("tool {} registered", pos[1]),
                Err(e) => {
                    eprintln!("tool register failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("run") => {
            if pos.len() < 2 {
                eprintln!("usage: qq tool run <name> [-- args...]");
                std::process::exit(2);
            }
            let extra: Vec<String> = args
                .iter()
                .skip_while(|a| a.as_str() != "--")
                .skip(1)
                .cloned()
                .collect();
            let mut brain = load_brain(store);
            match life::run_tool(store, &mut brain, &pos[1], &extra) {
                Ok(report) => {
                    println!("{report}");
                    store.save(&brain).expect("save Qumi");
                }
                Err(e) => {
                    eprintln!("tool run failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("usage: qq tool list|register|run");
            std::process::exit(2);
        }
    }
}

fn pc_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    match pos.first().map(|s| s.as_str()) {
        Some("setup") => match life::pc_setup(store) {
            Ok(report) => println!("{SKY}qq pc setup{RESET}\n{report}"),
            Err(e) => {
                eprintln!("pc setup failed: {e}");
                std::process::exit(1);
            }
        },
        _ => {
            let status = life::pc_status(store);
            println!("{SKY}qq pc status{RESET}");
            println!("  enabled : {}", status.enabled);
            println!("  qemu    : {}", status.qemu.as_deref().unwrap_or("not found"));
            println!("  RAM     : {}", status.ram_mb.map(|r| format!("{r} MB")).unwrap_or_else(|| "unknown".into()));
            println!("  capable : {}", status.capable);
            println!("  {DIM}{}{RESET}", status.note);
        }
    }
}

fn create_qumi(store: &store::Store, args: &[String]) {
    // qq create music|image|audio|video [prompt words] [--out path]
    // Media hooks: real tiny artifacts from her learned chunk walk,
    // labeled hooks — not diffusion/video/voice models.
    let mut out_path: Option<String> = None;
    let mut filtered: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--out" {
            out_path = args.get(i + 1).cloned();
            i += 2;
        } else {
            filtered.push(args[i].clone());
            i += 1;
        }
    }
    let (pos, _force) = positionals(&filtered);
    let mut brain = load_brain(store);
    let prompt = pos[1.min(pos.len())..].join(" ");
    match pos.first().map(|s| s.as_str()) {
        Some("music") => {
            let dest = out_path
                .or_else(|| pos.get(1).filter(|p| p.ends_with(".mid")).cloned())
                .unwrap_or_else(|| "qumi.mid".to_string());
            match life::create_music(&mut brain, std::path::Path::new(&dest)) {
                Ok((bytes, path)) => {
                    store.save(&brain).expect("save Qumi");
                    println!("{SKY}qq create music{RESET} {} bytes → {dest}", bytes);
                    println!("{DIM}dream walk: {}{RESET}", path.join(" → "));
                }
                Err(e) => {
                    eprintln!("create music failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some(kind @ ("image" | "audio" | "video")) => {
            let (default_name, label) = match kind {
                "image" => ("qumi.png", "image"),
                "audio" => ("qumi.wav", "audio"),
                _ => ("qumi.gif", "video"),
            };
            // Back-compat: `qq create image out.ppm` positional path.
            let positional_path = pos.get(1).filter(|p| {
                [".ppm", ".png", ".wav", ".mp3", ".ogg", ".gif", ".mp4", ".webm"].iter().any(|ext| p.ends_with(ext))
            }).cloned();
            let dest = out_path
                .or(positional_path)
                .unwrap_or_else(|| default_name.to_string());
            let prompt = if dest == pos.get(1).cloned().unwrap_or_default() {
                pos[2.min(pos.len())..].join(" ")
            } else {
                prompt
            };
            let result = match kind {
                "image" => media::create_image(&mut brain, &prompt, std::path::Path::new(&dest)),
                "audio" => media::create_audio(&mut brain, &prompt, std::path::Path::new(&dest)),
                _ => media::create_video(&mut brain, &prompt, std::path::Path::new(&dest)),
            };
            match result {
                Ok((bytes, walk)) => {
                    store.save(&brain).expect("save Qumi");
                    println!("{SKY}qq create {kind}{RESET} {bytes} bytes → {dest} ({label})");
                    println!("{DIM}chunk walk: {} · {}{RESET}", walk.join(" → "), media::HOOK_NOTE);
                }
                Err(e) => {
                    eprintln!("create {kind} failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("usage: qq create music|image|audio|video [prompt words] [--out path]");
            std::process::exit(2);
        }
    }
}

fn bake_qumi(store: &store::Store, args: &[String]) {
    let (pos, force) = positionals(args);
    let variant = pos.first().map(|s| s.as_str()).unwrap_or("low");
    let brain = load_brain(store);
    let default_name = format!("qumi-{variant}");
    let dest = neurons::export_path(pos.get(1).map(|s| s.as_str()).or(Some(&default_name)));
    match life::bake_train(store, &brain, variant, &dest, force) {
        Ok(report) => {
            println!("{SKY}qq bake-train{RESET} {} variant: {} bytes → {}",
                report.variant, report.bytes, report.path.display());
            if report.variant == "low" {
                println!("{DIM}quantized to int8-ish steps, pruned {} weak links, newest 20 episodes kept. Imports with qq import.{RESET}", report.pruned);
            } else {
                println!("{DIM}full precision. Imports with qq import.{RESET}");
            }
        }
        Err(e) => {
            eprintln!("bake-train failed: {e}");
            std::process::exit(1);
        }
    }
}

/// `qq setup [--qbits]`: generate her files. QBits are OFF by
/// default — only if the user enabled them during setup, via
/// --qbits or the interactive prompt on a tty.
fn setup_qumi(store: &store::Store, args: &[String]) {
    if args.iter().any(|a| a == "--datasets") {
        // handled after setup below via datasets_qumi
    }
    let want_qbits = args.iter().any(|a| a == "--qbits");
    let no_qbits = args.iter().any(|a| a == "--no-qbits");
    match store.setup() {
        Ok(report) => print!("{SKY}qq setup{RESET}\n{report}"),
        Err(e) => {
            eprintln!("setup failed: {e}");
            std::process::exit(1);
        }
    }
    if want_qbits {
        let _ = store.config_set("qbits_enabled", "true");
        println!("QBits enabled on this device (qbits_enabled=true). Spawn a sibling: qq qbit spawn <name> [--from-topic <chunk>|--blank]");
    } else if no_qbits {
        let _ = store.config_set("qbits_enabled", "false");
        println!("QBits off on this device. Existing QBit data, if any, is left untouched.");
    } else if store.config_get("qbits_enabled").is_none() {
        // Interactive opt-in only on a real terminal; scripts stay off.
        use std::io::IsTerminal;
        if std::io::stdin().is_terminal() {
            print!("Enable QBits (Qumi's sibling brains) on this device? [y/N] ");
            let _ = std::io::stdout().flush();
            let mut answer = String::new();
            let _ = std::io::stdin().lock().read_line(&mut answer);
            let yes = matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes");
            let _ = store.config_set("qbits_enabled", if yes { "true" } else { "false" });
            println!(
                "QBits {} on this device.",
                if yes { "enabled" } else { "off (default)" }
            );
        } else {
            let _ = store.config_set("qbits_enabled", "false");
            println!("QBits off by default (enable with: qq setup --qbits).");
        }
    } else {
        println!(
            "QBits {} on this device (change with qq setup --qbits / --no-qbits).",
            if qbits::qbits_enabled(store) { "enabled" } else { "off" }
        );
    }
    if args.iter().any(|a| a == "--datasets") {
        datasets_qumi(store, &["datasets".to_string(), "all".to_string()]);
    } else {
        println!("Initial datasets are in qq.agent/knowledge/ as data files; teach them with: qq datasets all");
    }
}

/// `qq daemon [--tick-secs N] [--ticks N]`: background presence.
/// She decides sleep/dream/nudge herself each tick; QBits too,
/// when enabled. systemd/Termux:Boot supervise it.
fn daemon_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let mut tick_secs = 30u64;
    let mut ticks: Option<u64> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => i += 2,
            "--tick-secs" => {
                tick_secs = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(30);
                i += 2;
            }
            "--ticks" => {
                ticks = args.get(i + 1).and_then(|v| v.parse().ok());
                i += 2;
            }
            other => {
                eprintln!("unknown daemon option: {other} (try: qq help)");
                std::process::exit(2);
            }
        }
    }
    // QBits tick inside the same loop via a wrapper: run daemon with
    // a tick hook by using autonomy directly when ticks are bounded;
    // unbounded daemon ticks QBits between Qumi ticks in autonomy.
    if let Err(e) = daemon_with_qbits(store, tick_secs, ticks) {
        eprintln!("daemon failed: {e}");
        std::process::exit(1);
    }
}

fn daemon_with_qbits(
    store: &store::Store,
    tick_secs: u64,
    max_ticks: Option<u64>,
) -> std::io::Result<()> {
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
        if let Ok(reports) = life::run_due_tasks(store, &mut brain, now) {
            for report in reports {
                println!("[{now}] automation: {report}");
            }
        }
        brain.body.heartbeat();
        let outcome = autonomy::tick(&mut brain, Some(store), now);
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
            println!("{EMBER}Qumi:{RESET} {}", fragment.join(" "));
        }
        store.save(&brain)?;
        for line in qbits::tick_qbits(store, now) {
            println!("[{now}] {line}");
        }
        ticks += 1;
        if max_ticks.map(|n| ticks >= n).unwrap_or(false) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(tick_secs.max(1)));
    }
    Ok(())
}

/// `qq train <file|-> [--resume] [limits]` | `--status` | `--cancel`.
/// Huge text, streamed sentence-wise, checkpointed, watchdogged:
/// if she suffers or the device locks up, it stops and says why.
fn train_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    if args.iter().any(|a| a == "--cancel") {
        match train::request_cancel(store) {
            Ok(()) => println!("{SKY}qq train{RESET} cancel requested — training will stop cleanly and report why."),
            Err(e) => {
                eprintln!("train --cancel failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let mut brain = load_brain(store);
    if args.iter().any(|a| a == "--status") {
        print!("{SKY}qq train --status{RESET}\n{}", train::train_status(store, &brain));
        return;
    }
    // Background: re-exec self without --background, log in the
    // dedicated temp dir (qq.agent/cache/tmp), return immediately.
    if args.iter().any(|a| a == "--background") {
        let tmp = agent::ensure_temp_dir(store).expect("temp dir");
        let log_path = tmp.join(format!("train-{}.log", life::now_unix()));
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("qq"));
        let child_args: Vec<String> = args
            .iter()
            .filter(|a| *a != "--background")
            .cloned()
            .collect();
        let log = std::fs::File::create(&log_path).expect("train log");
        let log_err = log.try_clone().expect("train log");
        match std::process::Command::new(&exe)
            .args(&child_args)
            .arg("--data-dir")
            .arg(&store.dir)
            .stdout(log)
            .stderr(log_err)
            .spawn()
        {
            Ok(child) => {
                println!(
                    "{SKY}qq train{RESET} running in background (pid {}) · temp {} · log {} · cancel: qq train --cancel · status: qq train --status",
                    child.id(),
                    tmp.display(),
                    log_path.display()
                );
                return;
            }
            Err(e) => {
                eprintln!("background train failed to start: {e}");
                std::process::exit(1);
            }
        }
    }
    // HF dataset train: qq train --hf-dataset owner/name file.jsonl [--epochs N]
    // Downloads (32MiB cap, token only from HF_TOKEN env, HTTPS in
    // the tls build) into qq.agent/datasets/, extracts text/pairs,
    // then trains like any file she was explicitly given.
    if let Some(pos) = args.iter().position(|a| a == "--hf-dataset") {
        let (Some(repo), Some(file)) = (args.get(pos + 1), args.get(pos + 2)) else {
            eprintln!("usage: qq train --hf-dataset <owner/name> <file.txt|jsonl|csv> [--epochs N]");
            std::process::exit(2);
        };
        let epochs: usize = args
            .iter()
            .position(|a| a == "--epochs")
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(1)
            .clamp(1, 20);
        println!(
            "{SKY}qq train{RESET} HF dataset {} (api {})",
            model::hf_dataset_resolve_url(repo, file),
            model::hf_dataset_api_url(repo)
        );
        let dest = match model::pull_hf_dataset(store, repo, file) {
            Ok(dest) => dest,
            Err(e) => {
                eprintln!("HF dataset download failed: {e}");
                std::process::exit(1);
            }
        };
        let raw = match std::fs::read_to_string(&dest) {
            Ok(raw) => raw,
            Err(e) => {
                eprintln!("HF dataset unreadable as text: {e}");
                std::process::exit(1);
            }
        };
        let (text, is_pairs) = train::dataset_text_to_trainable(&raw, file);
        if text.trim().is_empty() {
            eprintln!("HF dataset {file} had no extractable text/pairs — nothing trained, not faked");
            std::process::exit(1);
        }
        let mut brain = load_brain(store);
        if is_pairs {
            let (pairs, epochs) = agent::train_pairs(&mut brain, &text, epochs);
            store.save(&brain).expect("save Qumi");
            println!("{SKY}qq train{RESET} HF dataset pairs: {pairs} user:/qumi: pairs × {epochs} epochs learned from {}", dest.display());
        } else {
            let limits = train::TrainLimits::from_config(store);
            let mut last = |_p: &train::TrainProgress| {};
            for epoch in 1..=epochs {
                match train::train_text(store, &mut brain, &text, &limits, None, &mut last) {
                    Ok(report) => println!(
                        "  epoch {epoch}/{epochs}: {} sentences / {} chunks — {}",
                        report.progress.sentences,
                        report.progress.chunks_learned,
                        report.progress.stop_reason
                    ),
                    Err(e) => {
                        eprintln!("HF dataset train failed: {e}");
                        std::process::exit(1);
                    }
                }
            }
            println!("{SKY}qq train{RESET} HF dataset learned from {}", dest.display());
        }
        return;
    }
    // Scrape+train: consent-first, explicit flag per run.
    if let Some(pos) = args.iter().position(|a| a == "--scrape") {
        let Some(url) = args.get(pos + 1) else {
            eprintln!("usage: qq train --scrape <url> --consent [--background]");
            std::process::exit(2);
        };
        if !args.iter().any(|a| a == "--consent") {
            eprintln!("scrape+train needs --consent (her person agrees to this exact page). Nothing fetched.");
            std::process::exit(2);
        }
        let epochs: usize = args.iter().position(|a| a == "--epochs")
            .and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
            .unwrap_or(1).clamp(1, 20);
        let mut brain = load_brain(store);
        println!("{SKY}qq train{RESET} scrape+train {url} (consent given, {epochs} epochs, fetched once)");
        match scrape::scrape_train_epochs(&mut brain, url, epochs, true) {
            Ok(report) => {
                store.save(&brain).expect("save Qumi");
                println!(
                    "kept {} sentences x {} epochs, learned {} chunks; page discarded, source recorded",
                    report.sentences_kept, report.epochs, report.chunks_learned
                );
            }
            Err(e) => {
                eprintln!("scrape failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let mut limits = train::TrainLimits::from_config(store);
    let mut resume = false;
    let mut epochs: usize = 1;
    let mut pairs_mode = false;
    let mut source: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => i += 2,
            "--resume" => {
                resume = true;
                i += 1;
            }
            "--max-seconds" => {
                limits.max_seconds = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                i += 2;
            }
            "--max-new-associations" => {
                limits.max_new_associations =
                    args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                i += 2;
            }
            "--max-rss-mb" => {
                limits.max_rss_mb = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                i += 2;
            }
            "--chunks-per-sec" => {
                limits.max_chunks_per_sec =
                    args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                i += 2;
            }
            "--epochs" => {
                epochs = args
                    .get(i + 1)
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 20);
                i += 2;
            }
            "--pairs" => {
                pairs_mode = true;
                i += 1;
            }
            "--alongside" | "--consent" => {
                i += 1;
            }
            "--threads" => {
                let value = args.get(i + 1).cloned().unwrap_or_else(|| "all".into());
                limits.threads = config::resolve_threads_value(Some(&value));
                println!(
                    "threads: {} ({} cores on this device; chunking fans out, learning stays in order)",
                    limits.threads,
                    config::available_cores()
                );
                i += 2;
            }
            "--ram-percent" => {
                let pct: u64 = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(40);
                if let Some(budget) = agent::ram_budget_mb(pct) {
                    limits.max_rss_mb = budget;
                    println!("RAM guard: {pct}% of total = {budget} MB RSS budget (training cancels past it)");
                } else {
                    println!("RAM guard: total RAM unknown on this OS — percent budget cannot be proven; keeping RSS cap {} MB", limits.max_rss_mb);
                }
                i += 2;
            }
            other => {
                source = Some(other.to_string());
                i += 1;
            }
        }
    }
    let Some(source) = source else {
        eprintln!("usage: qq train <file|-> [--epochs N] [--pairs] [--background] [--ram-percent 40] [--resume]");
        eprintln!("       qq train --scrape <url> --consent [--background]");
        eprintln!("       qq train --status | qq train --cancel");
        std::process::exit(2);
    };
    // 40% RAM rule by default when total RAM is known and the
    // configured cap is looser than the budget.
    if let Some(budget) = agent::ram_budget_mb(40) {
        if limits.max_rss_mb == 0 || limits.max_rss_mb > budget {
            limits.max_rss_mb = budget;
        }
    }
    if agent::over_ram_budget(40) == Some(true) {
        println!("RAM guard: qq RSS already over 40% of total RAM — training cancelled before starting (40% rule).");
        return;
    }
    if args.iter().any(|a| a == "--alongside") {
        let text = if source == "-" {
            use std::io::Read as _;
            let mut buf = String::new();
            let _ = std::io::stdin().read_to_string(&mut buf);
            buf
        } else {
            match std::fs::read_to_string(&source) {
                Ok(t) => t,
                Err(e) => { eprintln!("train --alongside: {e}"); std::process::exit(1); }
            }
        };
        println!("{SKY}qq train --alongside{RESET} Option C: native + alongside model, {epochs} epochs, 40% RAM guard");
        match train::train_alongside(store, &mut brain, &text, epochs, &limits) {
            Ok(report) => {
                store.save(&brain).expect("save Qumi");
                println!("  native: {} sentences / {} chunks — {}",
                    report.native_sentences, report.native_chunks, report.stop_reason);
                println!("  growth: stage {} params ({})",
                    report.growth.chosen_stage_params, report.growth.note);
                if report.model_name.is_empty() {
                    println!("  alongside: {}", report.model_note);
                } else {
                    println!("  alongside {}: adapter loss {:?} -> {:?} ({})",
                        report.model_name, report.adapter_loss_before,
                        report.adapter_loss_after, report.model_note);
                }
            }
            Err(e) => { eprintln!("train --alongside failed: {e}"); std::process::exit(1); }
        }
        return;
    }
    if pairs_mode {
        let text = if source == "-" {
            use std::io::Read as _;
            let mut buf = String::new();
            let _ = std::io::stdin().read_to_string(&mut buf);
            buf
        } else {
            match std::fs::read_to_string(&source) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("train --pairs: {e}");
                    std::process::exit(1);
                }
            }
        };
        let (pairs, epochs) = agent::train_pairs(&mut brain, &text, epochs);
        store.save(&brain).expect("save Qumi");
        println!("{SKY}qq train{RESET} option B: {pairs} user:/qumi: pairs × {epochs} epochs learned");
        return;
    }
    {
        let p = body::proprioception(store);
        body::feel_body(&mut brain.body, &p);
        let (allowed, assessment) = brain.body.heavy_work_decision(&p.device_state(0.0));
        if !allowed {
            println!("Qumi postpones training — her device is {}: {}. Her decision, device stats reported honestly.",
                if assessment.exhausted { "exhausted" } else { "overwhelmed" },
                assessment.reasons.join("; "));
            return;
        }
        brain.body.spend_energy(0.05);
    }
    println!(
        "{SKY}qq train{RESET} {source} — streamed in chunks, checkpointed, watchdog on (Ctrl-C or `qq train --cancel` stops cleanly; she reports why)"
    );
    let mut last_print = std::time::Instant::now();
    let mut progress = |p: &train::TrainProgress| {
        if last_print.elapsed().as_millis() >= 500 || !p.running {
            last_print = std::time::Instant::now();
            let total = p
                .bytes_total
                .map(|t| format!("/{t}"))
                .unwrap_or_default();
            let eta = p
                .eta_secs()
                .map(|e| format!(" · ETA {e:.0}s"))
                .unwrap_or_default();
            println!(
                "  {} bytes{} · {} sentences · {} chunks ({:.0}/s) · +{} associations{}",
                p.bytes_done,
                total,
                p.sentences,
                p.chunks_learned,
                p.rate_chunks_per_sec(),
                p.new_associations,
                eta
            );
        }
    };
    let mut result = if source == "-" {
        train::train_stdin(store, &mut brain, &limits, None, &mut progress)
    } else {
        train::train_file(
            store,
            &mut brain,
            std::path::Path::new(&source),
            resume,
            &limits,
            None,
            &mut progress,
        )
    };
    // Extra epochs: fresh passes over the file (stdin can't rewind).
    if source != "-" {
        for epoch in 2..=epochs {
            if result.is_err() {
                break;
            }
            println!("  epoch {epoch}/{epochs}");
            result = train::train_file(
                store,
                &mut brain,
                std::path::Path::new(&source),
                false,
                &limits,
                None,
                &mut progress,
            );
        }
    } else if epochs > 1 {
        println!("{DIM}epochs>1 needs a file (stdin cannot rewind); ran 1 epoch{DIM}", DIM = DIM);
    }
    match result {
        Ok(report) => {
            let p = &report.progress;
            println!(
                "training stopped: {}",
                p.stop_reason
            );
            println!(
                "learned {} sentences / {} chunks (+{} associations, pruned {} during) in {:.1}s; checkpoint at byte {} (resumed from {})",
                p.sentences,
                p.chunks_learned,
                p.new_associations,
                report.pruned_during,
                p.elapsed_secs,
                report.checkpoint_bytes,
                report.resumed_from_bytes
            );
            if p.stop_reason != "completed" {
                println!("{DIM}resume when ready: qq train {source} --resume{DIM}", DIM = DIM);
            }
        }
        Err(e) => {
            eprintln!("train failed: {e}");
            std::process::exit(1);
        }
    }
}

/// `qq qbit spawn|list|say|teach|stats|check-links|rhythm|hubs|play|share|export` — siblings,
/// opt-in only (enabled during setup). Share is mom's explicit call.
fn qbit_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let (pos, force) = positionals(args);
    let sub = pos.first().map(|s| s.as_str());
    // list is allowed to explain itself even when disabled.
    if sub != Some("list") {
        if let Err(e) = qbits::require_enabled(store) {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
    match sub {
        Some("list") | None => {
            if !qbits::qbits_enabled(store) {
                println!("QBits are off on this device (enable in setup: qq setup --qbits). Existing QBit data, if any, is untouched.");
                return;
            }
            let names = qbits::list_qbits(store);
            if names.is_empty() {
                println!("no QBits yet. Spawn a sibling: qq qbit spawn <name> [--from-topic <chunk>|--blank]");
            }
            for name in names {
                match qbits::load_qbit(store, &name) {
                    Ok((_qs, qbit)) => println!(
                        "{name} · chunks {} · mood {:.2} · curiosity {:.2}",
                        qbit.nodes.len(),
                        qbit.mood,
                        qbit.curiosity
                    ),
                    Err(e) => println!("{name} · ({e})"),
                }
            }
        }
        Some("spawn") => {
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq qbit spawn <name> [--from-topic <chunk>|--blank]");
                std::process::exit(2);
            };
            let mut from_topic: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--from-topic" {
                    from_topic = args.get(i + 1).cloned();
                    i += 2;
                } else {
                    i += 1;
                }
            }
            let brain = load_brain(store);
            match qbits::spawn(store, &brain, name, from_topic.as_deref()) {
                Ok(report) => println!("{SKY}qq qbit spawn{RESET} {report}"),
                Err(e) => {
                    eprintln!("qbit spawn failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("say") | Some("teach") => {
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq qbit say <name> \"...\"");
                std::process::exit(2);
            };
            let text = pos[2..].join(" ");
            if text.is_empty() {
                eprintln!("usage: qq qbit say <name> \"...\"");
                std::process::exit(2);
            }
            match qbits::say(store, name, &text) {
                Ok(reply) => println!("{EMBER}{name}:{RESET} {}", reply.join(" ")),
                Err(e) => {
                    eprintln!("qbit say failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("stats") => {
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq qbit stats <name> [--tiny|--link-health|--sequence-health]");
                std::process::exit(2);
            };
            if args.iter().any(|a| a == "--link-health") {
                // Own counts-only link health, no ranking/pruning.
                match qbits::link_health(store, name) {
                    Ok(report) => print!("{report}"),
                    Err(e) => {
                        eprintln!("qbit stats failed: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            if args.iter().any(|a| a == "--sequence-health") {
                // Own counts-only sequence health, no ranking/pruning.
                match qbits::sequence_health(store, name) {
                    Ok(report) => print!("{report}"),
                    Err(e) => {
                        eprintln!("qbit stats failed: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            if args.iter().any(|a| a == "--tiny") {
                // One counts-only line under its own name, no ranking.
                match qbits::tiny_stats(store, name) {
                    Ok(line) => print!("{line}"),
                    Err(e) => {
                        eprintln!("qbit stats failed: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            match qbits::stats(store, name) {
                Ok(stats) => print!("{SKY}qq qbit stats{RESET}\n{stats}"),
                Err(e) => {
                    eprintln!("qbit stats failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("check-links") => {
            // Read-only sibling integrity peek: load, report, save nothing.
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq qbit check-links <name>");
                std::process::exit(2);
            };
            match qbits::check_links(store, name) {
                Ok(report) => {
                    println!("{SKY}qq qbit check-links{RESET} {DIM}([facts] read-only \u{2014} nothing repaired or pruned){RESET}");
                    print!("{report}");
                }
                Err(e) => {
                    eprintln!("qbit check-links failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("rhythm") => {
            // Read-only sibling rhythm: load, report, save nothing.
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq qbit rhythm <name> [--limit N]");
                std::process::exit(2);
            };
            let limit = args.windows(2)
                .find(|w| w[0] == "--limit")
                .and_then(|w| w[1].parse::<usize>().ok())
                .unwrap_or(14).clamp(1, 100);
            match qbits::rhythm(store, name, limit) {
                Ok(report) => {
                    println!("{SKY}qq qbit rhythm{RESET} {DIM}([facts] only, per UTC day \u{2014} no streaks, no guilt){RESET}");
                    print!("{report}");
                }
                Err(e) => {
                    eprintln!("qbit rhythm failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("hubs") => {
            // Read-only sibling hubs: load, report, save nothing.
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq qbit hubs <name> [--limit N]");
                std::process::exit(2);
            };
            let limit = args.windows(2)
                .find(|w| w[0] == "--limit")
                .and_then(|w| w[1].parse::<usize>().ok())
                .unwrap_or(12).clamp(1, 100);
            match qbits::hubs(store, name, limit) {
                Ok(report) => {
                    println!("{SKY}qq qbit hubs{RESET} {DIM}([facts] most-connected first, read-only \u{2014} nothing auto-linked or pruned){RESET}");
                    print!("{report}");
                }
                Err(e) => {
                    eprintln!("qbit hubs failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("play") => {
            // Read-only sibling game: load, report, save nothing.
            let (Some(name), Some(game)) =
                (pos.get(1), pos.get(2).map(|s| s.as_str()))
            else {
                eprintln!("usage: qq qbit play <name> tug-of-war|next-word|prev-or-next [chunk]");
                std::process::exit(2);
            };
            let guess = pos.get(3).map(|s| s.as_str());
            let played = match game {
                "tug-of-war" => qbits::play_tug_of_war(store, name, guess),
                "next-word" => qbits::play_next_word(store, name, guess),
                "prev-or-next" => qbits::play_prev_or_next(store, name, guess),
                _ => {
                    eprintln!("usage: qq qbit play <name> tug-of-war|next-word|prev-or-next [chunk]");
                    std::process::exit(2);
                }
            };
            match played {
                Ok(round) => {
                    println!("{SKY}{game}?{RESET} {DIM}([facts] only, read-only — guessing teaches nothing){RESET}");
                    print!("{round}");
                }
                Err(e) => {
                    eprintln!("qbit play failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("share") => {
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq qbit share <name>");
                std::process::exit(2);
            };
            let mut brain = load_brain(store);
            match qbits::share(store, &mut brain, name) {
                Ok(report) => {
                    store.save(&brain).expect("save Qumi");
                    println!("{SKY}qq qbit share{RESET} sibling teaching, on mom's command:");
                    println!(
                        "  {name} → Qumi: {} associations, {} transitions (top chunks: {})",
                        report.qbit_to_qumi_edges,
                        report.qbit_to_qumi_transitions,
                        report.top_shared.join(", ")
                    );
                    println!(
                        "  Qumi → {name}: {} associations, {} transitions",
                        report.qumi_to_qbit_edges, report.qumi_to_qbit_transitions
                    );
                    println!("{DIM}recorded as episodes (qbit:{name}); conflicts resolve through her thinker weights.{RESET}");
                }
                Err(e) => {
                    eprintln!("qbit share failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("export") => {
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq qbit export <name> [path]");
                std::process::exit(2);
            };
            let default_name = format!("{name}.neurons");
            let dest = neurons::export_path(pos.get(2).map(|s| s.as_str()).or(Some(&default_name)));
            match qbits::export_qbit(store, name, &dest, force) {
                Ok(report) => println!(
                    "{SKY}qq qbit export{RESET} QBit {name}: {} files, {} bytes → {}",
                    report.files,
                    report.bytes,
                    report.path.display()
                ),
                Err(e) => {
                    eprintln!("qbit export failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("usage: qq qbit spawn|list|say|teach|stats|check-links|rhythm|hubs|play|share|export");
            std::process::exit(2);
        }
    }
}

fn learn_code_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    let Some(path) = pos.first() else {
        eprintln!("usage: qq learn-code <path>");
        std::process::exit(2);
    };
    let mut brain = load_brain(store);
    let limits = train::TrainLimits::from_config(store);
    match senses::learn_code(&mut brain, std::path::Path::new(path), &limits) {
        Ok(report) => {
            store.save(&brain).expect("save Qumi");
            println!("{SKY}qq learn-code{RESET} {path}");
            println!(
                "{} files · {} lines · {} chunks learned (+{} associations) — {}",
                report.files, report.lines, report.chunks_learned,
                report.new_associations, report.stop_reason
            );
            println!("{DIM}local code only; remote repos via qq scrape-internet limits, honestly.{RESET}");
        }
        Err(e) => {
            eprintln!("learn-code failed: {e}");
            std::process::exit(1);
        }
    }
}

fn see_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    let Some(path) = pos.first() else {
        eprintln!("usage: qq see <image.ppm> [caption words]");
        std::process::exit(2);
    };
    let caption = pos[1..].join(" ");
    let mut brain = load_brain(store);
    match senses::see_image(&mut brain, std::path::Path::new(path), &caption) {
        Ok(chunks) => {
            store.save(&brain).expect("save Qumi");
            println!("{SKY}qq see{RESET} {path}");
            println!("{EMBER}Qumi sees:{RESET} {}", chunks.join(" "));
            println!("{DIM}PPM only for now; PNG/JPEG future, not faked.{RESET}");
        }
        Err(e) => {
            eprintln!("see failed: {e}");
            std::process::exit(1);
        }
    }
}

fn voice_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    let mut brain = load_brain(store);
    if pos.first().map(|s| s.as_str()) == Some("listen") {
        match senses::listen() {
            Ok(text) => {
                println!("{SKY}heard:{RESET} {text}");
                respond(&mut brain, &text, false);
                store.save(&brain).expect("save Qumi");
            }
            Err(e) => {
                eprintln!("voice listen: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let text = if pos.is_empty() {
        "hello".to_string()
    } else {
        pos.join(" ")
    };
    let reply = respond(&mut brain, &text, false);
    store.save(&brain).expect("save Qumi");
    match senses::speak(&reply.join(" ")) {
        Ok(report) => println!("{DIM}({report}){RESET}"),
        Err(e) => println!("{DIM}(voice unavailable: {e}){RESET}"),
    }
}

fn eval_qumi(store: &store::Store) {
    let mut brain = load_brain(store);
    let report = growth::run_eval(&mut brain);
    store.save(&brain).expect("save Qumi");
    println!("{SKY}qq eval{RESET} sandbox copy — her real memory untouched, only scores kept");
    println!("{}", report.bars());
    println!("  growth chart:");
    println!("{}", growth::growth_chart(&brain));
}

fn learn_repo_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    let Some(path) = pos.first() else {
        eprintln!("usage: qq learn-repo <local repo path>");
        std::process::exit(2);
    };
    if path.starts_with("http://") || path.starts_with("https://") {
        // Remote repo URL: scrape limits apply, no git cloning in qq.
        println!("{SKY}qq learn-repo{RESET} remote URL — reading via scrape-internet limits (no cloning, honest)");
        let mut brain = load_brain(store);
        match scrape::fetch(path) {
            Ok(body) => {
                let text = scrape::html_to_text(&String::from_utf8_lossy(&body));
                let report = scrape::learn_from_text(&mut brain, &text, path);
                store.save(&brain).expect("save Qumi");
                println!("kept {} sentences, learned {} chunks, page discarded", report.sentences_kept, report.chunks_learned);
            }
            Err(e) => { eprintln!("learn-repo scrape failed: {e}"); std::process::exit(1); }
        }
        return;
    }
    let mut brain = load_brain(store);
    let limits = train::TrainLimits::from_config(store);
    match growth::learn_repo(&mut brain, std::path::Path::new(path), &limits) {
        Ok(report) => {
            store.save(&brain).expect("save Qumi");
            println!("{SKY}qq learn-repo{RESET} {path}");
            println!("{} files · {} lines · {} chunks learned · {} skipped (.git/binaries/ignored) — {}",
                report.files, report.lines, report.chunks_learned, report.skipped, report.stop_reason);
        }
        Err(e) => { eprintln!("learn-repo failed: {e}"); std::process::exit(1); }
    }
}

fn ask_tool_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    let Some(name) = pos.first() else {
        eprintln!("usage: qq ask-tool <name> \"...\"");
        std::process::exit(2);
    };
    let prompt = pos[1..].join(" ");
    if prompt.is_empty() {
        eprintln!("usage: qq ask-tool <name> \"...\"");
        std::process::exit(2);
    }
    let mut brain = load_brain(store);
    match growth::ask_tool(store, &mut brain, name, &prompt) {
        Ok(report) => {
            store.save(&brain).expect("save Qumi");
            println!("{SKY}qq ask-tool{RESET} {report}");
        }
        Err(e) => { eprintln!("ask-tool failed: {e}"); std::process::exit(1); }
    }
}

fn sync_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    // device identity for sync metadata, generated once by qq.
    if store.config_get("device_id").is_none() {
        let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "device".into());
        let _ = store.config_set("device_id", &format!("{host}-{}", std::process::id() % 100000));
    }
    let merge = args.iter().any(|a| a == "--merge");
    let replace = args.iter().any(|a| a == "--replace");
    let (pos, force) = positionals(args);
    let pos: Vec<String> = pos.into_iter().filter(|a| a != "--merge" && a != "--replace").collect();
    match pos.first().map(|s| s.as_str()) {
        Some("export") => {
            let dest = neurons::export_path(pos.get(1).map(|s| s.as_str()));
            match neurons::export(store, &dest, force) {
                Ok(report) => println!("{SKY}qq sync export{RESET} {} files, {} bytes → {} (sync metadata inside)",
                    report.files, report.bytes, report.path.display()),
                Err(e) => { eprintln!("sync export failed: {e}"); std::process::exit(1); }
            }
        }
        Some("import") => {
            let Some(src) = pos.get(1) else {
                eprintln!("usage: qq sync import <file.neurons> --merge|--replace");
                std::process::exit(2);
            };
            if merge == replace {
                eprintln!("sync import needs an explicit choice: --merge (union, backup first) or --replace (overwrite, backup first). She is never silently overwritten.");
                std::process::exit(2);
            }
            let mode = if merge { neurons::SyncMode::Merge } else { neurons::SyncMode::Replace };
            match neurons::sync_import(store, std::path::Path::new(src), mode) {
                Ok(report) => {
                    println!("{SKY}qq sync import{RESET} mode {:?}", report.mode);
                    if let Some(warning) = &report.conflict_warning {
                        println!("{EMBER}conflict warning:{RESET} {warning}");
                    }
                    println!("from device {:?} exported unix {} · merged +{} associations, +{} episodes · backup {}",
                        report.device_id, report.exported_unix,
                        report.merged_associations, report.merged_episodes,
                        report.backup_dir.map(|p| p.display().to_string()).unwrap_or_else(|| "none needed".into()));
                }
                Err(e) => { eprintln!("sync import failed: {e}"); std::process::exit(1); }
            }
        }
        _ => {
            eprintln!("usage: qq sync export [path] | qq sync import <file.neurons> --merge|--replace");
            std::process::exit(2);
        }
    }
}

fn learn_files_qumi(store: &store::Store, args: &[String]) {
    let (pos, _force) = positionals(args);
    let Some(path) = pos.first() else {
        eprintln!("usage: qq learn-files <granted-folder>");
        std::process::exit(2);
    };
    let mut brain = load_brain(store);
    match files::learn_files(store, &mut brain, std::path::Path::new(path), 20, 4 * 1024 * 1024) {
        Ok(r) => {
            store.save(&brain).expect("save Qumi");
            println!("{SKY}qq learn-files{RESET} {path}");
            println!("scanned {} · learned {} files · {} chunks · skipped {} sensitive, {} unchanged — {}",
                r.scanned, r.learned_files, r.chunks_learned, r.skipped_sensitive, r.skipped_unchanged, r.stop_reason);
        }
        Err(e) => { eprintln!("learn-files failed: {e}"); std::process::exit(1); }
    }
}


/// `qq datasets [yn|english|math|all]` — teach initial DATA files.
fn datasets_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let which = args.get(1).map(|s| s.as_str()).unwrap_or("all");
    if !matches!(which, "yn" | "english" | "math" | "conversation" | "all") {
        eprintln!("usage: qq datasets [yn|english|math|conversation|all]");
        std::process::exit(2);
    }
    let mut brain = load_brain(store);
    match agent::learn_initial_datasets(store, &mut brain, which) {
        Ok(report) => {
            store.save(&brain).expect("save Qumi");
            println!(
                "{SKY}qq datasets{RESET} {which}: Y/N {} words · english {} rows · math {} rows · conversation {} pairs · {} chunks learned (data files in qq.agent/knowledge/, editable; provenance README.md)",
                report.yn_words, report.english_rows, report.math_rows, report.conversation_rows, report.chunks_learned
            );
        }
        Err(e) => {
            eprintln!("datasets failed: {e}");
            std::process::exit(1);
        }
    }
}

/// `qq memory list|short <title> <text...>|long <name> <text...>`
fn memory_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let (pos, _force) = positionals(args);
    match pos.first().map(|s| s.as_str()) {
        Some("short") => {
            let title = pos.get(1).cloned().unwrap_or_else(|| "note".into());
            let body = pos[2.min(pos.len())..].join(" ");
            match agent::write_short_memory(store, &title, &body) {
                Ok(path) => println!("short memory → {}", path.display()),
                Err(e) => { eprintln!("memory failed: {e}"); std::process::exit(1); }
            }
        }
        Some("long") => {
            let name = pos.get(1).cloned().unwrap_or_else(|| "memory".into());
            let body = pos[2.min(pos.len())..].join(" ");
            match agent::write_long_memory(store, &name, &body) {
                Ok(path) => println!("long memory → {}", path.display()),
                Err(e) => { eprintln!("memory failed: {e}"); std::process::exit(1); }
            }
        }
        _ => {
            let (short, long) = agent::list_memories(store);
            println!("{SKY}qq memory{RESET}");
            println!("  short_mem ({} active, max {}): {}", short.len(), agent::short_mem_max(store), short.join(", "));
            println!("  long_mem ({}): {}", long.len(), long.join(", "));
        }
    }
}

/// `qq model check <file.gguf> [--context N] [--ram-gb N] [--free-gb N]`
/// and `qq model sideload <file.gguf> [--force] [--context N]`
/// (sideload also accepts --ram-gb/--free-gb). Assessment only —
/// no inference is run or promised. check exits 1 on TooMuch;
/// sideload refuses TooMuch (copying nothing) unless --force.
fn model_check_or_sideload(store: &store::Store, args: &[String]) {
    let usage = "usage: qq model check <file.gguf> [--context N] [--ram-gb N] [--free-gb N]\n       qq model sideload <file.gguf> [--force] [--context N] [--ram-gb N] [--free-gb N]";
    let (pos, options) = match model::parse_model_check_options(&args[1..]) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("{e}\n{usage}");
            std::process::exit(2);
        }
    };
    let (Some(command), Some(path)) = (pos.first(), pos.get(1)) else {
        eprintln!("{usage}");
        std::process::exit(2);
    };
    if pos.len() > 2 {
        eprintln!("unexpected extra argument: {}\n{usage}", pos[2]);
        std::process::exit(2);
    }
    if command == "check" && options.force {
        eprintln!("qq model check takes no --force (check never copies)\n{usage}");
        std::process::exit(2);
    }
    let path = std::path::Path::new(path);
    let device = model::device_specs_for(&options);
    if command == "check" {
        match model::inspect_for_sideload(path) {
            Ok(info) => {
                let assessment = model::assess_model(&info, device, options.context);
                print!(
                    "{SKY}qq model check{RESET}\n{}",
                    model::assessment_report(path, &info, device, options.context, &assessment)
                );
                if assessment.verdict == model::Verdict::TooMuch {
                    std::process::exit(1);
                }
            }
            Err(e) => {
                eprintln!("model check failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // sideload registers into the models dir, so she must be born.
    ensure_born(store);
    let _ = agent::ensure_agent_layout(store);
    match model::sideload_model(store, path, device, options.context, options.force) {
        Ok(report) => {
            print!(
                "{SKY}qq model sideload{RESET}\n{}",
                model::assessment_report(
                    path,
                    &report.info,
                    device,
                    options.context,
                    &report.assessment
                )
            );
            println!(
                "  sideloaded {} · {:.1} MB → {}\n  manifest → {}",
                report.entry.name,
                report.entry.bytes as f64 / 1_048_576.0,
                report.model_path.display(),
                report.manifest_path.display()
            );
            if report.forced && report.assessment.verdict == model::Verdict::TooMuch {
                println!("  forced past a TooMuch verdict at your word — expect OOM/storage pain");
            }
        }
        Err(e) => {
            // Show the numbers behind a refusal when we can.
            if let Ok(info) = model::inspect_for_sideload(path) {
                let assessment = model::assess_model(&info, device, options.context);
                print!(
                    "{SKY}qq model sideload{RESET}\n{}",
                    model::assessment_report(path, &info, device, options.context, &assessment)
                );
            }
            eprintln!("model sideload failed: {e}");
            std::process::exit(1);
        }
    }
}

/// `qq model ...` — GGUF/HF scaffolding, honest about inference.
fn model_qumi(store: &store::Store, args: &[String]) {
    // check/sideload parse their flags strictly (values must not
    // leak into positionals). check is read-only: no brain is born
    // or touched just to judge a file.
    let (dispatch_pos, _) = positionals(args);
    if matches!(dispatch_pos.first().map(|s| s.as_str()), Some("check") | Some("sideload")) {
        model_check_or_sideload(store, args);
        return;
    }
    ensure_born(store);
    let _ = agent::ensure_agent_layout(store);
    let compress = args.iter().any(|a| a == "--compress");
    let (pos, _force) = positionals(args);
    let pos: Vec<String> = pos.into_iter().filter(|a| a != "--compress").collect();
    match pos.first().map(|s| s.as_str()) {
        Some("hf-info") => {
            let Some(repo) = pos.get(1) else {
                eprintln!("usage: qq model hf-info <owner/name> [--dataset]");
                std::process::exit(2);
            };
            let result = if args.iter().any(|a| a == "--dataset") {
                model::hf_dataset_info(repo)
            } else {
                model::hf_model_info(repo)
            };
            match result {
                Ok(info) => {
                    println!("{SKY}qq model hf-info{RESET} {}", info.id);
                    println!("  license : {}", info.license.as_deref().unwrap_or("unknown (pull would refuse)"));
                    println!("  gated   : {} · private: {}", info.gated, info.private);
                    println!("  files   : {}", info.siblings.iter().take(20)
                        .cloned().collect::<Vec<_>>().join(", "));
                }
                Err(e) => { eprintln!("hf-info failed: {e}"); std::process::exit(1); }
            }
        }
        Some("list") | None => {
            let models = model::list_models(store);
            println!("{SKY}qq model list{RESET} ({})", model::models_dir(store).display());
            if models.is_empty() {
                println!("  none yet — qq model pull <owner/name> <file.gguf> or qq model add <file.gguf>");
            }
            for m in models {
                println!(
                    "  {} · {} · {:.1} MB{} · {}",
                    m.name,
                    m.file,
                    m.bytes as f64 / 1_048_576.0,
                    if m.compressed { " (chunk-compressed)" } else { "" },
                    m.source
                );
            }
            println!("{DIM}note: {}{RESET}", model::INFERENCE_NOTE);
        }
        Some("pull") => {
            let Some(repo) = pos.get(1) else {
                eprintln!("usage: qq model pull <owner/name> <file.gguf> [--compress]");
                std::process::exit(2);
            };
            let repo = match model::validate_hf_repo(repo) {
                Ok(r) => r,
                Err(e) => { eprintln!("{e}"); std::process::exit(2); }
            };
            let Some(file) = pos.get(2) else {
                // No file named: show the API endpoint + how to pick.
                // Listing siblings needs HTTPS (tls build) — try the
                // scrape fetcher and report honestly either way.
                println!("{SKY}qq model pull{RESET} {repo}");
                println!("  api: {}", model::hf_api_url(&repo));
                match scrape::fetch(&model::hf_api_url(&repo)) {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes);
                        let mut found = Vec::new();
                        for part in text.split("\"rfilename\":\"").skip(1) {
                            if let Some(name) = part.split('"').next() {
                                if name.ends_with(".gguf") {
                                    found.push(name.to_string());
                                }
                            }
                        }
                        if found.is_empty() {
                            println!("  no .gguf files listed in that repo");
                        } else {
                            println!("  .gguf files:");
                            for f in found.iter().take(20) {
                                println!("    qq model pull {repo} {f}");
                            }
                        }
                    }
                    Err(e) => println!("  could not list files: {e}"),
                }
                println!("{DIM}token: only if you supply HF_TOKEN env for gated models; never stored{RESET}");
                return;
            };
            println!(
                "{SKY}qq model pull{RESET} {} (token: {})",
                model::hf_resolve_url(&repo, file),
                if model::hf_token_from_env().is_some() { "from env" } else { "none" }
            );
            match model::pull_hf_model(store, &repo, file, compress) {
                Ok(entry) => println!(
                    "pulled {} · {:.1} MB{} → qq.agent/models/{}/{}",
                    entry.name,
                    entry.bytes as f64 / 1_048_576.0,
                    if entry.compressed { " (chunk-compressed)" } else { "" },
                    entry.name,
                    entry.file
                ),
                Err(e) => { eprintln!("model pull failed: {e}"); std::process::exit(1); }
            }
            println!("{DIM}note: {}{RESET}", model::INFERENCE_NOTE);
        }
        Some("add") => {
            let Some(path) = pos.get(1) else {
                eprintln!("usage: qq model add <file.gguf> [--compress]");
                std::process::exit(2);
            };
            match model::add_local_model(store, std::path::Path::new(path), compress) {
                Ok(entry) => println!(
                    "added {} · {:.1} MB{} → qq.agent/models/{}/{}",
                    entry.name,
                    entry.bytes as f64 / 1_048_576.0,
                    if entry.compressed { " (chunk-compressed)" } else { "" },
                    entry.name,
                    entry.file
                ),
                Err(e) => { eprintln!("model add failed: {e}"); std::process::exit(1); }
            }
        }
        Some("inspect") => {
            let Some(path) = pos.get(1) else {
                eprintln!("usage: qq model inspect <file.gguf>");
                std::process::exit(2);
            };
            match model::inspect_gguf_file(std::path::Path::new(path)) {
                Ok(header) => print!("{SKY}qq model inspect{RESET} {path}\n{}", model::gguf_summary(&header)),
                Err(e) => { eprintln!("inspect failed: {e}"); std::process::exit(1); }
            }
        }
        Some("compress") => {
            let (Some(input), Some(output)) = (pos.get(1), pos.get(2)) else {
                eprintln!("usage: qq model compress <in> <out.quChunk>");
                std::process::exit(2);
            };
            match model::compress_file(std::path::Path::new(input), std::path::Path::new(output), 1024 * 1024) {
                Ok(r) => println!(
                    "compressed {} → {} bytes in {} chunks → {output}",
                    r.original_bytes, r.stored_bytes, r.chunks
                ),
                Err(e) => { eprintln!("compress failed: {e}"); std::process::exit(1); }
            }
        }
        Some("decompress") => {
            let (Some(input), Some(output)) = (pos.get(1), pos.get(2)) else {
                eprintln!("usage: qq model decompress <in.quChunk> <out>");
                std::process::exit(2);
            };
            match model::decompress_file(std::path::Path::new(input), std::path::Path::new(output)) {
                Ok(r) => println!(
                    "decompressed {} chunks → {} bytes → {output}",
                    r.chunks, r.original_bytes
                ),
                Err(e) => { eprintln!("decompress failed: {e}"); std::process::exit(1); }
            }
        }
        Some("select") => {
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq model select <name|none>");
                std::process::exit(2);
            };
            match config::select_model(store, name) {
                Ok(message) => println!("{SKY}qq model select{RESET} {message}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("vocab") => {
            let Some(target) = pos.get(1) else {
                eprintln!("usage: qq model vocab <file.gguf|registry-name> [limit]");
                std::process::exit(2);
            };
            let path = if std::path::Path::new(target).exists() {
                std::path::PathBuf::from(target)
            } else {
                match model::model_file_path(store, target) {
                    Some(p) => p,
                    None => {
                        eprintln!("no such file or registered model: {target}");
                        std::process::exit(1);
                    }
                }
            };
            let limit: usize = pos.get(2).and_then(|v| v.parse().ok()).unwrap_or(64);
            match model::inspect_gguf_file(&path) {
                Ok(header) => {
                    println!(
                        "{SKY}qq model vocab{RESET} {} tokens · {} merges · arch {} · params {}",
                        header.vocab.len(),
                        header.merges.len(),
                        header.architecture().unwrap_or("unknown"),
                        header.total_params()
                    );
                    for (i, token) in header.vocab.iter().take(limit).enumerate() {
                        println!("  {i}: {token}");
                    }
                    if header.vocab.len() > limit {
                        println!("  … {} more", header.vocab.len() - limit);
                    }
                }
                Err(e) => {
                    eprintln!("vocab failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("generate") => {
            // qq model generate <name|file.gguf> "prompt" [--max N]
            // Tiny pure-Rust llama, streamed token by token, labeled
            // as the model's output (Option C alongside).
            let Some(target) = pos.get(1) else {
                eprintln!("usage: qq model generate <name|file.gguf> \"prompt\" [--max N]");
                std::process::exit(2);
            };
            let max_tokens: usize = args
                .iter()
                .position(|a| a == "--max")
                .and_then(|i| args.get(i + 1))
                .and_then(|v| v.parse().ok())
                .unwrap_or(32);
            let prompt = pos[2.min(pos.len())..]
                .iter()
                .filter(|w| !w.starts_with("--"))
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let path = if std::path::Path::new(target).exists() {
                std::path::PathBuf::from(target)
            } else {
                match model::model_file_path(store, target) {
                    Some(p) => p,
                    None => {
                        eprintln!("no such file or registered model: {target} (qq model list)");
                        std::process::exit(1);
                    }
                }
            };
            match model::TinyLlama::load(&path) {
                Ok(llama) => {
                    print!("{SKY}[model {target}]{RESET} ");
                    let stdout = std::io::stdout();
                    let result = llama.generate(&prompt, max_tokens, |piece| {
                        print!("{piece}");
                        let _ = stdout.lock().flush();
                    });
                    println!();
                    match result {
                        Ok(_) => println!(
                            "{DIM}tiny pure-Rust llama (dim {} · {} layers · vocab {}) — model output, not Qumi's{RESET}",
                            llama.config.dim, llama.config.layers, llama.config.vocab_size
                        ),
                        Err(e) => {
                            eprintln!("model generate failed: {e}");
                            std::process::exit(1);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("model generate refused: {e}");
                    std::process::exit(1);
                }
            }
        }
        Some("demo-file") => {
            let path = pos.get(1).cloned().unwrap_or_else(|| "demo.gguf".into());
            match std::fs::write(&path, model::synthetic_gguf()) {
                Ok(()) => println!("wrote synthetic GGUF header file → {path} (test fixture, no weights)"),
                Err(e) => { eprintln!("demo-file failed: {e}"); std::process::exit(1); }
            }
        }
        Some(other) => {
            eprintln!("unknown model command: {other} (try: qq help)");
            std::process::exit(2);
        }
    }
}


/// `qq tools list|run <name> [arg...] [--consent]` — assistant
/// tool registry; sensitive platform tools refuse honestly.
fn tools_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let consent = args.iter().any(|a| a == "--consent");
    let (pos, _force) = positionals(args);
    let pos: Vec<String> = pos.into_iter().filter(|a| a != "--consent").collect();
    match pos.first().map(|s| s.as_str()) {
        Some("list") | None => {
            println!("{SKY}qq tools{RESET} assistant actions (permission · risk · consent)");
            for t in tools::catalog() {
                println!("  {:<16} {:<12} {:<10} {}{} — {}{}",
                    t.name, t.permission, t.risk,
                    if t.needs_consent { "consent " } else { "" },
                    if t.available { "available" } else { "UNAVAILABLE in core" },
                    t.description,
                    if t.note.is_empty() { String::new() } else { format!(" ({})", t.note) });
            }
        }
        Some("run") => {
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq tools run <name> [arg...] [--consent]");
                std::process::exit(2);
            };
            let arg = pos[2..].join(" ");
            let mut brain = load_brain(store);
            match tools::run_tool(store, &mut brain, name, &arg, consent) {
                Ok(out) => {
                    store.save(&brain).expect("save Qumi");
                    println!("{SKY}qq tools {name}{RESET}\n{out}");
                }
                Err(e) => { eprintln!("tool failed: {e}"); std::process::exit(1); }
            }
        }
        _ => { eprintln!("usage: qq tools list|run <name> [arg] [--consent]"); std::process::exit(2); }
    }
}

/// `qq work ...` — workload sharing queue for connected devices.
fn work_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let _ = agent::ensure_agent_layout(store);
    let consent = args.iter().any(|a| a == "--consent");
    let (pos, _force) = positionals(args);
    let pos: Vec<String> = pos.into_iter().filter(|a| a != "--consent").collect();
    match pos.first().map(|s| s.as_str()) {
        Some("devices") | None => {
            let devices = work::list_devices(store);
            println!("{SKY}qq work devices{RESET} {} registered", devices.len());
            for d in devices {
                println!("  {} · {} · last seen {}", d.id, d.kind, d.last_seen);
            }
        }
        Some("register") => {
            let Some(name) = pos.get(1) else {
                eprintln!("usage: qq work register <name> [kind]");
                std::process::exit(2);
            };
            match work::register_device(store, name, pos.get(2).map(|s| s.as_str()).unwrap_or("")) {
                Ok(d) => println!("{SKY}qq work{RESET} registered {} ({})", d.id, d.kind),
                Err(e) => { eprintln!("register failed: {e}"); std::process::exit(1); }
            }
        }
        Some("jobs") => {
            for job in work::list_jobs(store) {
                println!("  {} · {} · {} · claimed_by={} · {}",
                    job.id, job.kind, job.status, job.claimed_by,
                    job.payload.chars().take(60).collect::<String>());
            }
        }
        Some("enqueue") => {
            let Some(kind) = pos.get(1) else {
                eprintln!("usage: qq work enqueue <kind> <payload...> [--consent]");
                std::process::exit(2);
            };
            let payload = pos[2..].join(" ");
            match work::enqueue_job(store, kind, &payload, consent) {
                Ok(job) => println!("{SKY}qq work{RESET} queued {} ({})", job.id, job.kind),
                Err(e) => { eprintln!("enqueue failed: {e}"); std::process::exit(1); }
            }
        }
        Some("claim") => {
            let Some(device) = pos.get(1) else {
                eprintln!("usage: qq work claim <device>");
                std::process::exit(2);
            };
            match work::claim_job(store, device) {
                Ok(Some(job)) => println!("claimed {} ({})\npayload: {}", job.id, job.kind, job.payload),
                Ok(None) => println!("no queued jobs"),
                Err(e) => { eprintln!("claim failed: {e}"); std::process::exit(1); }
            }
        }
        Some("run") => {
            let Some(id) = pos.get(1) else {
                eprintln!("usage: qq work run <job-id>");
                std::process::exit(2);
            };
            let _ = work::register_device(store, "host", "qq-cli");
            let Some(job) = work::get_job(store, id) else {
                eprintln!("no job {id}");
                std::process::exit(1);
            };
            let job = if job.status == "queued" {
                match work::claim_job(store, "host") {
                    Ok(Some(claimed)) if claimed.id == job.id => claimed,
                    _ => job,
                }
            } else { job };
            let mut brain = load_brain(store);
            match work::execute_job(store, &mut brain, &job) {
                Ok(result) => {
                    store.save(&brain).expect("save Qumi");
                    let _ = work::complete_job(store, id, &job.claimed_by, &result, true);
                    println!("{SKY}qq work run{RESET} {} done\n{result}", job.id);
                }
                Err(e) => {
                    let _ = work::complete_job(store, id, &job.claimed_by, &e, false);
                    eprintln!("job failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("usage: qq work devices|register|jobs|enqueue|claim|run");
            std::process::exit(2);
        }
    }
}

/// `qq think-train [--examples N] [--epochs N]`
fn think_train_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let get = |flag: &str, default: usize| args.iter().position(|a| a == flag)
        .and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default);
    let mut brain = load_brain(store);
    let report = think::train_think(&mut brain, get("--examples", 48), get("--epochs", 6));
    store.save(&brain).expect("save Qumi");
    println!("{SKY}qq think-train{RESET} {} computed examples x {} epochs",
        report.examples, report.epochs);
    println!("  probes correct {} -> {} · think block emitted in {}/12 probes",
        report.correct_before, report.correct_after, report.think_emitted_after);
    println!("{DIM}math stays computed at reply time; this trains her weights to reason first{RESET}");
}

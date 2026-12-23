//! qq — Qumi's one tiny package.
//! Commands: qq setup | qq (talk) | qq say "..." | qq stats |
//!           qq scrape-internet | qq export | qq import
//! Std-only ANSI TUI for the heartbeat: ratatui+crossterm would be pretty,
//! but zero dependencies keeps the binary tiny and Termux build simple.
//! Her spoken tokens are generated from learned associations only —
//! UI labels below are the shell talking, never Qumi's lines.

mod autonomy;
mod body;
mod brain;
mod scrape;
mod chunker;
mod diary;
mod files;
mod growth;
mod life;
mod neurons;
mod qbits;
mod senses;
mod serve;
mod store;
mod train;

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
    if let Ok(p) = std::env::var("QUMI_HOME") {
        return PathBuf::from(p);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".qumi")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("talk");
    let store = store::Store::new(data_dir(&args));

    match cmd {
        "setup" => setup_qumi(&store, &args),
        "stats" => {
            ensure_born(&store);
            let brain = store.load().expect("load Qumi");
            println!("{SKY}Qumi{RESET} (self-human-model, heartbeat 0.6.0)");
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
        }
        "say" => {
            ensure_born(&store);
            let mut words = Vec::new();
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--data-dir" {
                    i += 2; // skip flag and its value — not words for Qumi
                    continue;
                }
                words.push(args[i].clone());
                i += 1;
            }
            let text = words.join(" ");
            let mut brain = store.load().expect("load Qumi");
            respond(&mut brain, &text, false);
            store.save(&brain).expect("save Qumi");
        }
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
            let mut brain = load_brain(&store);
            match diary::diary(&store, &mut brain, 5) {
                Ok(entries) => print!("{SKY}Qumi's diary{RESET} {DIM}([facts] = system facts, [Qumi fragment] = her generated words){RESET}\n{entries}"),
                Err(e) => { eprintln!("diary failed: {e}"); std::process::exit(1); }
            }
        }
        "body" => body_qumi(&store, &args),
        "talk" => talk(&store),
        "help" | "--help" | "-h" => {
            println!("qq — Qumi, one tiny package");
            println!("  qq setup [--qbits] generate her files on this device (no bloat);");
            println!("                    --qbits enables QBit siblings (off by default)");
            println!("  qq                talk to her (TUI)");
            println!("  qq say \"...\"      say one thing, she learns + replies");
            println!("  qq stats          chunks, associations, mood, curiosity");
            println!("  qq scrape-internet <url|topic>");
            println!("                    she reads it, learns distilled chunks,");
            println!("                    page discarded, source recorded.");
            println!("  qq export [path]  bundle all her data into one .neurons file");
            println!("                    (default ./qumi.neurons; --force to overwrite)");
            println!("  qq import <file.neurons>");
            println!("                    restore her from a .neurons file");
            println!("                    (--force over an existing Qumi, backs her up first)");
            println!("  qq serve [--port N] [--lan]");
            println!("                    talk to her through a local website");
            println!("                    (default http://127.0.0.1:7777, this device only;");
            println!("                    --lan = local network + access token)");
            println!("  qq daemon [--tick-secs N] [--ticks N]");
            println!("                    background presence: she decides sleep/dream/nudge herself");
            println!("                    (systemd/Termux:Boot files generated by qq setup, not installed)");
            println!("  qq train <file|-> [--resume]  feed her a huge text, streamed + checkpointed");
            println!("  qq train --status last training report + why it stopped + resume offer");
            println!("  qq train --cancel stop a running training cleanly (she reports why)");
            println!("  qq sleep          FORCE only: she normally decides herself (daemon/TUI/GUI)");
            println!("  qq dream [--seed N]  FORCE only: idle association walk, logged in .quThink");
            println!("  qq nudge          FORCE only: her fragment, or honest quiet");
            println!("  qq qbit spawn <name> [--from-topic <chunk>|--blank]  sibling brain (opt-in only)");
            println!("  qq qbit list|say <name> \"...\"|stats <name>|share <name>|export <name> [path]");
            println!("                    QBits exist only if enabled in setup: qq setup --qbits");
            println!("  qq shards [recall \"...\"]  write topic shards / recall streaming them");
            println!("  qq automate list|add|run-due  tasks in .qumi-config (>=1 min)");
            println!("  qq tool list|register|run     tools she learns outcomes from");
            println!("  qq pc status|setup            her little FlairiumOS PC (honest)");
            println!("  qq create music|image [path]  .mid / .ppm from her weights");
            println!("  qq bake-train low|high [path] .neurons variant for low/high-end");
            println!("  qq flairiumos [setup]  detect + generate first-boot config/unit/desktop/AirCake draft (future)");
            println!("  qq termux-setup   Android/Termux fit: small budgets, phone screen, pkg list");
            println!("  qq learn-code <path>  learn code patterns from a local file/dir (capped)");
            println!("  qq learn-files <dir>  learn text files in a granted folder (consent-first, sensitive names skipped, caps)");
            println!("  qq see <image.ppm> [caption]  vision bits: colors/brightness chunks (PPM only)");
            println!("  qq voice \"...\"    speak her reply if TTS exists; qq voice listen if STT exists");
            println!("  qq body [status|heal|immune]  her body systems (functional analogies)");
            println!("  qq diary          her diary from her own state (facts vs her fragments)");
            println!("  qq eval           growth test on a sandbox copy (never pollutes her memory)");
            println!("  qq learn-repo <path>  learn code+docs patterns from a local repo (capped, .git skipped)");
            println!("  qq ask-tool <name> \"...\"  ask a registered tool (Buffy/ChatGPT entry), learn from answer");
            println!("  qq sync export [path]  export .neurons with sync metadata (device/version/episodes)");
            println!("  qq sync import <file.neurons> --merge|--replace  conflict-safe sync (backup first)");
            println!("  --data-dir PATH   where she lives (default ~/.qumi, or $QUMI_HOME)");
        }
        other => {
            eprintln!("unknown command: {other} (try: qq help)");
            std::process::exit(2);
        }
    }
}

fn ensure_born(store: &store::Store) {
    if !store.is_born() {
        let _ = store.setup();
    }
}

/// Learn from the input, then stream her generated reply token by token.
fn respond(brain: &mut brain::Brain, text: &str, stream_delay: bool) -> Vec<String> {
    let chunks = chunker::chunk(text);
    print!("{EMBER}Qumi:{RESET} ");
    let stdout = std::io::stdout();
    // "…" is a UI thinking marker, not Qumi's words: it appears when
    // her thinker weighs competing continuations or stops unsure.
    let out = brain.respond_to_events(&chunks, "talk", |event| match event {
        brain::GenEvent::Thinking(_) => {
            print!("{DIM}…{RESET} ");
            let _ = stdout.lock().flush();
            if stream_delay {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        brain::GenEvent::Token(token) => {
            print!("{token} ");
            let _ = stdout.lock().flush();
            if stream_delay {
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        }
    });
    println!();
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
    println!("{SKY}╭─ Qumi ─────────────────────────────╮{RESET}");
    println!("{SKY}│{RESET} self-human-model · heartbeat 0.6.0 {SKY}│{RESET}");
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
                respond(&mut brain, line, true);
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
    let (pos, force) = positionals(args);
    let dest = neurons::export_path(pos.first().map(|s| s.as_str()));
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
    let (pos, force) = positionals(args);
    let Some(src) = pos.first() else {
        eprintln!("usage: qq import <file.neurons> [--force]");
        std::process::exit(2);
    };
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

/// `qq serve [--port N] [--lan]` — her local website.
fn serve_qumi(store: &store::Store, args: &[String]) {
    ensure_born(store);
    let mut port = serve::DEFAULT_PORT;
    let mut lan = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => i += 2,
            "--port" => {
                match args.get(i + 1).and_then(|v| v.parse::<u16>().ok()) {
                    Some(p) => port = p,
                    None => {
                        eprintln!("usage: qq serve [--port N] [--lan]");
                        std::process::exit(2);
                    }
                }
                i += 2;
            }
            "--lan" => {
                lan = true;
                i += 1;
            }
            other => {
                eprintln!("unknown serve option: {other} (try: qq help)");
                std::process::exit(2);
            }
        }
    }
    // serve() needs ownership of the store; rebuild from the same dir.
    let owned = store::Store::new(store.dir.clone());
    if let Err(e) = serve::serve(owned, port, lan) {
        eprintln!("serve failed: {e}");
        std::process::exit(1);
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
    let (pos, _force) = positionals(args);
    let mut brain = load_brain(store);
    match pos.first().map(|s| s.as_str()) {
        Some("music") => {
            let dest = pos.get(1).cloned().unwrap_or_else(|| "qumi.mid".to_string());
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
        Some("image") => {
            let dest = pos.get(1).cloned().unwrap_or_else(|| "qumi.ppm".to_string());
            match life::create_image(&brain, std::path::Path::new(&dest)) {
                Ok(bytes) => println!("{SKY}qq create image{RESET} {} bytes → {dest} (PPM, sky-to-ember, her chunks as blobs)", bytes),
                Err(e) => {
                    eprintln!("create image failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("usage: qq create music|image [path]");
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
    let mut limits = train::TrainLimits::from_config(store);
    let mut resume = false;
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
            other => {
                source = Some(other.to_string());
                i += 1;
            }
        }
    }
    let Some(source) = source else {
        eprintln!("usage: qq train <file|-> [--resume] [--max-seconds N] [--max-new-associations N] [--max-rss-mb N] [--chunks-per-sec N]");
        eprintln!("       qq train --status | qq train --cancel");
        std::process::exit(2);
    };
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
    let progress = |p: &train::TrainProgress| {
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
    let result = if source == "-" {
        train::train_stdin(store, &mut brain, &limits, None, progress)
    } else {
        train::train_file(
            store,
            &mut brain,
            std::path::Path::new(&source),
            resume,
            &limits,
            None,
            progress,
        )
    };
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

/// `qq qbit spawn|list|say|teach|stats|share|export` — siblings,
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
                eprintln!("usage: qq qbit stats <name>");
                std::process::exit(2);
            };
            match qbits::stats(store, name) {
                Ok(stats) => print!("{SKY}qq qbit stats{RESET}\n{stats}"),
                Err(e) => {
                    eprintln!("qbit stats failed: {e}");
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
            eprintln!("usage: qq qbit spawn|list|say|teach|stats|share|export");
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

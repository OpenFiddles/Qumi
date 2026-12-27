//! qumi-model-manager CLI: check / sideload / context-demo.
//! No inference — inspection, warnings, registration, context budget.
use qumi_model_manager::*;
use std::path::{Path, PathBuf};

fn flag(args: &[String], name: &str, default: f64) -> f64 {
    args.windows(2)
        .find(|w| w[0] == name)
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(default)
}
fn flag_str(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn print_assessment(info: &ModelInfo, a: &Assessment) {
    println!("model: {} ({})", if info.name.is_empty() { "unnamed" } else { &info.name }, info.architecture);
    println!("params: {:.1}M  quantization: {}  file: {:.2} GB",
        info.params as f64 / 1e6, info.quantization, gb(info.file_bytes));
    println!("context max: {}  layers: {}  embedding: {}  kv heads: {}",
        info.context_max, info.layers, info.embedding, info.head_count_kv);
    println!("estimate @ {} ctx: weights {:.2} GB + KV {:.2} GB + overhead {:.2} GB = {:.2} GB RAM ({:.0}% of device)",
        a.estimate.context_tokens, gb(a.estimate.weights_bytes),
        gb(a.estimate.kv_cache_bytes), gb(a.estimate.runtime_overhead_bytes),
        gb(a.estimate.total_bytes), a.ram_fraction * 100.0);
    println!("recommended context for this device: {}", a.recommended_context);
    println!("verdict: {:?}", a.verdict);
    for w in &a.warnings {
        println!("  warning: {w}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    let device = DeviceSpecs::from_gb(flag(&args, "--ram-gb", 4.0), flag(&args, "--free-gb", 8.0));
    let context = flag(&args, "--context", 4096.0) as u64;
    match cmd {
        "check" => {
            let path = args.get(2).expect("usage: check <file.gguf> [--ram-gb N] [--free-gb N] [--context N]");
            let info = inspect_gguf(Path::new(path)).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1) });
            print_assessment(&info, &assess(&info, device, context));
        }
        "sideload" => {
            let path = args.get(2).expect("usage: sideload <file.gguf> [--into DIR] [--force] [--ram-gb N] [--free-gb N] [--context N]");
            let into = flag_str(&args, "--into").map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("qq.agent/models"));
            let info = inspect_gguf(Path::new(path)).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1) });
            print_assessment(&info, &assess(&info, device, context));
            match sideload(Path::new(path), &into, device, context, args.iter().any(|a| a == "--force")) {
                Ok(m) => println!("registered: {}", m.display()),
                Err(e) => { eprintln!("{e}"); std::process::exit(2); }
            }
        }
        "context-demo" => {
            let window = flag(&args, "--window", 4096.0) as u64;
            let mut w = ContextWindow::new(window, window / 4);
            w.pin("system", "You are Qumi, Alyshia's AI. Learn little by little. Be kind.");
            for i in 0..40 {
                w.push("user", &format!("Day {i}: we talked about topic {i} and it mattered. There was a second sentence too."));
                w.push("qumi", &format!("I remember topic {i}. It connects to what I learned before."));
            }
            for (role, text) in w.render() {
                println!("{role}: {text}");
            }
            println!("stats: {:?}", w.stats());
        }
        _ => {
            println!("qumi-model-manager — custom model sideload + context window (no inference)");
            println!("  check <file.gguf> [--ram-gb 4] [--free-gb 8] [--context 4096]");
            println!("  sideload <file.gguf> [--into qq.agent/models] [--force] [--ram-gb N] [--free-gb N] [--context N]");
            println!("  context-demo [--window 4096]");
        }
    }
}

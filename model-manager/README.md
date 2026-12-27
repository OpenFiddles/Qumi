# qumi-model-manager

Custom-model sideload + context-window management for Qumi. Std-only
Rust, zero dependencies, **no inference** (never faked).

Inspiration: PocketPal AI's on-device model picker / download manager —
but Qumi-first and prettier: Material You picker in the app, this crate
is the honest engine underneath it.

## What it does

- **Inspect** any sideloaded `.gguf` from its header only (≤64 MiB read):
  architecture, params (summed from tensor dims), dominant quantization,
  context max, layers, embedding, KV heads.
- **Estimate memory** for a chosen context window:
  weights (bits-per-weight per ggml type) + KV cache
  (`2 · layers · kv_dim · context · 2B`, f16) + runtime overhead pad.
  Estimates are labelled estimates.
- **Warn against device specs** (`DeviceSpecs { ram, free_storage }`):
  - file doesn't fit storage → `TooMuch`, sideload refused
  - <1 GB storage would remain → `Tight`
  - estimate >90% of RAM → `TooMuch` (likely OOM); >65% → `Tight`
    (Android + Qumi herself need room; other apps get killed)
  - KV cache alone >25% of RAM → warn, lower the context
  - context above model max → clamped with warning
  - recommends the largest context (512…32768 steps) fitting ≤60% RAM
- **Sideload**: copy into `qq.agent/models/` (sanitized name) + write a
  `<name>.model.json` manifest (params, quant, verdict, warnings,
  context setting + recommendation). `TooMuch` is refused unless the
  user explicitly forces it after seeing the warnings.
- **Context window** shared by Qumi's brain and the companion smol LLM:
  - budget = window − output reserve
  - pinned chunks (identity/system) never evicted
  - recent messages verbatim; long messages chunked at
    sentence/word boundaries (chunking principle)
  - over budget → oldest verbatim summarized **upward** into labelled
    extractive summary chunks; summaries summarize again (L1, L2, …)
  - token counts are estimates (~4 chars/token) until a real
    tokenizer count replaces them

## CLI

```sh
cargo run -- check model.gguf --ram-gb 4 --free-gb 8 --context 4096
cargo run -- sideload model.gguf --into qq.agent/models --ram-gb 4 --free-gb 8
cargo run -- context-demo --window 4096
```

## Wiring (next, deliberate)

Built as a standalone crate so it does not collide with in-flight
`qq/src/model.rs` work. Wire-in points when that lands:
`qq model check|sideload`, Android Material You model picker
(file picker → verdict screen → context slider bounded by
`recommended_context`), dashboard Models section. The inference
engine (tiny pure-Rust llama in `qq`, or a future llama.cpp-class
engine) decides what actually runs; this crate only gates and budgets.

# Custom models: sideload, specs warnings, context window

Alyshia, 2026-12-26: *"if the user want, they can sideload custom model
based on their specs, warn if it's too much or little memory room.
Also Qumi needs a context window."* PocketPal AI is the inspiration
(on-device model picker/download manager), not the look — Qumi-first,
Material You.

## Design

1. **Sideload anything GGUF.** User picks a file; Qumi inspects the
   header before copying anything.
2. **Specs check first.** Device RAM + free storage vs. estimated
   weights + KV cache (for the chosen context) + overhead:
   - `Ok` — fits with room for Android and Qumi herself.
   - `Tight` — >65% RAM, or <1 GB storage left, or KV cache >25% RAM.
     Warn, allow.
   - `TooMuch` — >90% RAM or file bigger than free storage. Refuse
     unless the user forces it after seeing the numbers.
3. **Context is a setting with a recommendation.** Slider bounded by
   the model max; default = largest context fitting ≤60% RAM. Bigger
   context = bigger KV cache, shown live as GB.
4. **Context window management** (Qumi brain + companion smol LLM):
   pinned identity, recent verbatim, older summarized upward in
   labelled chunks, output reserve. Same chunking principle as her
   brain: hold active chunks, summarize the rest.
5. **No fake inference.** Registering a model does not claim it runs.
   The engine's honest caps decide that, per model.

## Implementation

`model-manager/` crate (std-only): GGUF inspect, memory estimate,
assessment/warnings, sideload + JSON manifest, `ContextWindow`.
5/5 tests. CLI: `check`, `sideload`, `context-demo`.

Wired in 1.0.0-rc1 (2026-12-27): `qq model check|sideload`
(Ok/Tight/TooMuch, TooMuch refused unless --force, manifest.json +
registry model.txt), Android Compose Models picker (SAF file -> GGUF
header facts -> verdict -> context slider 512..32768 -> confirm copy;
TooMuch needs force checkbox), dashboard Models section
(GET /api/models, POST /api/models/check, token-gated). Registering
a model is not inference; qq tiny-llama caps still decide generation.

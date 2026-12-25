# Qumi size budget — ~15 MB compiled

PDF rule: "The minimum size we can go when all is compiled to .apk, exe,
ipa, whatever, is about 15mb. Unless we can expand more, ask me first."

## What counts

- **Counts:** the compiled app artifact a user downloads/installs —
  `.apk` (per ABI split if shipped that way), desktop `.exe`/binary/`.app`,
  `.ipa` — including bundled libraries (`libqq.so` and any others; PDF
  allows more libraries if needed) and bundled assets/icons.
- **Does not count as app size** (but must still be honest in UI):
  user-downloaded models (open-weight/GGUF), her brain/data
  (`qq.data/`, `.neurons`, memories), datasets downloaded after install.
  If a dataset/model is ever *bundled* into the artifact, it counts.
- **libqq-minimum.so** (Android <10) has its own PDF target: ~3 MB.

## Budget table (targets, not measurements)

| Artifact | Budget | Measured | Notes |
|---|---|---|---|
| Android APK | ≤ ~15 MB | not measured here | Material 3 build will be heavier than WebView fallback (PDF accepts this). Measure per-ABI. |
| Desktop exe/binary | ≤ ~15 MB | stub only (see below) | egui chosen for small static binary; real GUI size unknown until built. |
| iOS IPA | ≤ ~15 MB | not measured | Nothing has compiled yet (no Mac in writing env). SwiftUI client, no bundled model. |
| libqq-minimum.so | ~3 MB | not measured here | Current libqq becomes the minimum for Android <10. |

No number in this file is a measurement unless a command + date is given.
Do not quote targets as results.

## How size is kept down

- Rust release profile (desktop): `strip`, `opt-level = "z"`, LTO,
  `codegen-units = 1`, `panic = "abort"` — already in `desktop/Cargo.toml`.
  Re-verify `panic = "abort"` before any FFI into libqq.
- Feature-gate heavy deps (desktop `gui`/egui) so core builds stay tiny
  and every heavy addition is a deliberate, measured step.
- No webview on desktop; no bundled model/dataset in any artifact without
  Alyshia's explicit go-ahead.
- CI reports sizes: `qq-ci`, `qumi-desktop`, and `qumi-android` workflows
  print artifact sizes on every run. A size regression should be visible
  in CI logs before it ships.

## Measurement log

| Date | Artifact | Size | How measured |
|---|---|---|---|
| 2026-12-25 | desktop scaffold stub (Linux x86_64, release) | 302 KB | `cargo build --release` + `ls -lh target/release/qumi-desktop` in the scaffold tree; stub is std-only, so this says nothing about the future egui GUI size. |

Add a row for every real artifact measurement. If any artifact would pass
~15 MB, stop and ask Alyshia first (PDF rule) — with the measured number
and what caused the growth.

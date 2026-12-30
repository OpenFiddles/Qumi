# Qumi

Qumi is a local, on-device AI. She is a self-human-model (SHM). She learns
little by little from conversation, from your feedback (yes/no/good/bad),
from training text, and, only with your permission, from files on the
device. She does not need a cloud account, a subscription, or a server.
Alyshia is her mom.

Qumi is written in Rust. The Rust core in [`qq/`](qq/) is the brain. It
builds as one small binary with no default crate dependencies. An optional
`tls` feature adds HTTPS support for scraping.

## Folder layout

- [`qq/`](qq/) — Rust core. The `qq` binary, brain, body systems, training,
  diary, local web page, and `.neurons` export/import.
- [`android/`](android/) — Android app. A Java shell and a Jetpack Compose
  version, with the Rust `qq` binary cross-compiled and bundled in the APK.
- [`android-minimum/`](android-minimum/) — Small WebView shell for weaker
  phones, also running the Rust `qq` binary.
- [`dashboard/`](dashboard/) — Rust dashboard service with embedded
  HTML/CSS/JS.
- [`desktop/`](desktop/) — Rust desktop scaffold for Windows, macOS, and
  Linux.
- [`model-manager/`](model-manager/) — Rust crate and CLI for custom GGUF
  model checks, sideloading, memory warnings, and context windows.
- [`ios/`](ios/) — Swift iOS scaffold.
- [`dataset/`](dataset/) — Starter training data and its generator.
- [`docs/`](docs/) — Project docs.

## Docs

- [`docs/CUSTOM-MODELS.md`](docs/CUSTOM-MODELS.md) — Custom GGUF models,
  memory checks, and the context window.
- [`docs/V1-RC-STATUS.md`](docs/V1-RC-STATUS.md) — Qumi 1.0.0 release
  candidate status.
- [`docs/PDF-AUDIT-2026-12-26.md`](docs/PDF-AUDIT-2026-12-26.md) — Audit
  of the planned features across the apps.

More docs are in [`docs/`](docs/).

## Build and test the Rust part

`qq` (Rust core):

```sh
cd qq
cargo build --release
cargo test --locked
./target/release/qq setup
./target/release/qq
```

For HTTPS scraping support:

```sh
cd qq
cargo build --release --features tls
```

On Termux, run `pkg install rust` first. On a desktop, use any Rust
toolchain.

Other Rust crates:

```sh
cd dashboard && cargo test && cargo build --release
cd desktop && cargo test && cargo build --release
cd model-manager && cargo test && cargo build --release
```

The Android APK build is in [`android/README.md`](android/README.md). It
needs the Android SDK, the NDK, and the Rust Android targets.

## License

Qumi is licensed under GPL-3.0. See [`LICENSE`](LICENSE).

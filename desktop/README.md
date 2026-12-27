# Qumi desktop (Windows / macOS / Linux) — SCAFFOLD

**Status: scaffold.** What exists is a std-only Rust core stub
(`src/main.rs`, unit-tested) covering the portable `qq.data/` layout and a
host-reachability probe. There is **no GUI yet, no embedded qq server yet,
and no installer yet** — this README is the plan for those, labelled as
such. Do not describe this as "the desktop app" until the egui shell
exists and a release binary has been measured.

Per the PDF plan: desktop gets a portable app *or* an installer, uses an
advanced Rust UI library, is **not Liquid Glass** (glass is Apple-OS-only;
desktop is solid Ember), can host the server / connect to another server /
take load off other devices, can train in the background while you talk to
her, and follows the RAM rules in `../docs/COMPATIBILITY.md`
(80% cap, 40%/40% while talking + training, overridable in settings).

## UI library choice: egui (+ eframe), feature-gated, not yet a dependency

Candidates from the plan: egui, iced, slint.

- **egui/eframe — chosen.** Immediate-mode, pure Rust, single static
  binary, no webview and no system UI toolkit to ship. Typical stripped
  release binaries are a few MB, which leaves real headroom inside the
  ~15 MB compiled budget (`../docs/SIZE-BUDGET.md`) for libqq and assets.
  Custom-drawn UI also fits "no generic/stock look, math-based animation"
  (spring easing computed per-frame is natural in immediate mode) and the
  distinct Ember look. Downside: accessibility and native feel are weaker
  than a retained toolkit; text input/IME needs care.
- **iced — not chosen.** Retained Elm-style architecture is nice, but the
  default wgpu renderer pulls a much larger dependency/binary footprint,
  risking the 15 MB budget before libqq is even linked.
- **slint — not chosen.** Good performance and a declarative language, but
  adds a compiler/runtime and licensing considerations to review, and a
  second language for UI; heavier process for a tiny open-and-free app.

These size expectations are **unmeasured for Qumi** — no egui binary has
been built here. When the GUI slice starts: add `eframe` behind the `gui`
feature in `Cargo.toml`, build `--release`, record the real size in
`../docs/SIZE-BUDGET.md`, and revisit this choice if it busts the budget.
Ask Alyshia before expanding past ~15 MB (PDF rule).

## What the stub does today

```sh
cargo run -- --help
cargo run -- --init                 # create qq.data/ beside the exe
cargo run -- --data-dir /tmp/qq     # ...or somewhere explicit
cargo run -- --check-host http://127.0.0.1:8080   # GET /dashboard probe
cargo run -- --dashboard            # prints the dashboard concept
cargo test
```

- Portable rule: `qq.data/` is created **beside the executable**, wherever
  the .exe/app file lives (PDF). Layout inside mirrors the PDF files:
  `qq.agent/system/prompt/`, `qq.agent/cache/`,
  `qq.agent/brain/short_mem/`, `qq.agent/brain/long_mem/`,
  `qq.agent/knowledge/`, plus `tmp/` as the dedicated temp directory for
  long background operations.
- `--check-host` proves a qq host answers on `/dashboard`; it does not
  render the dashboard. The dashboard itself (sidebar: Connected Devices,
  Statistics, Web Page, Settings; bar-graph statistics; chat) is served by
  qq's local server — the desktop app will either open/embed that page or
  embed the qq server directly. That decision belongs with the qq server
  work, not this scaffold.

## Installer / packaging notes (plan, none built)

- **Windows:** portable `.exe` + `qq.data/` beside it is the baseline.
  Installer option later: NSIS or WiX MSI, per-user install, data in
  `%APPDATA%` for installed builds (portable keeps `qq.data/`). Unsigned
  builds will trigger SmartScreen; code signing is a later Alyshia
  decision (certificate cost/identity), never a CI secret added silently.
- **macOS:** `.app` bundle; portable layout means `qq.data/` beside the
  `.app` (not inside the signed bundle). DMG for distribution later.
  Notarization needs an Apple Developer account — same gate as iOS,
  lowest priority. Note the PDF permission rule for macOS: sensitive
  permissions in a hidden menu, all off by default.
- **Linux:** portable tarball/AppImage-style single binary + `qq.data/`
  beside it. (PDF: Linux same as Windows, sensitive menu beside regular
  permissions, not hidden.)
- All platforms: warn about unofficial builds ("could be spies") in the
  installer/first-run and permissions UI — see `../docs/PERMISSIONS.md`.

## Permissions on desktop (plan)

Windows/Linux: sensitive-permission menu right beside regular permissions.
macOS: hidden menu, all off by default. Everything off by default
everywhere; she trains from permitted data only while asleep or when
forced. Nothing in this stub requests any permission.

## Update 2026-12-26 (AREA C): real shell (TUI + web UI)

egui/eframe is **not in the offline crate registry** available here, so
instead of faking a GUI the desktop app is now a real std-only shell
(380 KB release binary, measured):

- **Terminal chat** (default): streaming NDJSON chat with the qq host
  (think lines shown, tokens as they arrive). `--chat "hi"` one-shot.
- **Local web UI** (`--serve`, 127.0.0.1:7788, solid Ember): chat with
  live token streaming, settings form. LAN bind (`--lan`) refused
  without `QUMI_DESKTOP_TOKEN`.
- **Host/connect**: `--host http://…` or persisted `host=` setting;
  `--check-host`, `--stats`, `--train-file <path>` (qq caps apply).
- **RAM settings**: `ram_cap_percent` (80) / `train_ram_percent` (40)
  validated 5–95, persisted in `qq.data/desktop-settings.kv` (no tokens
  in the file); real total RAM on Linux (`/proc/meminfo`) / macOS
  (`sysctl`), train budget computed from caps. Windows RAM is honestly
  `null` until FFI lands.
- Portable `qq.data/` beside the exe, as before. When eframe is
  vendored it slots behind the `gui` feature reusing this client code.

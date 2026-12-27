# libqq-dashboard — Qumi dashboard as a separate service

Std-only Rust service (no crates.io dependencies). HTML/JS/CSS live in
`static/` and are embedded in the binary — allowed here because this is the
dashboard *service*, not the phone app UI. Qumi is she/her throughout.

## Run it

```sh
cd dashboard
cargo build --release
QUMI_DASH_TOKEN='pick-a-long-token' ./target/release/libqq-dashboard
# open http://127.0.0.1:7878/ and enter the token
```

LAN access (other devices): add `--bind 0.0.0.0`. Only do that with a long
token — anyone on the network can then reach the page (the API still needs
the token; with no token set the API refuses everything, fail-closed).

Options: `--port`, `--data-dir` (dreams/diary/train inbox), `--share-dir`
(the only folder files can be sent to/from), `--models-dir` (sideloaded
models; default `<data-dir>/qq.agent/models`, else `<data-dir>/models`),
`--tools system|termux|bundled`.
Config file via `QUMI_DASH_CONFIG=path` (`key=value` lines; token still
comes from the environment so it never sits in a file we write back).

## Sections

Connected Devices · Statistics · Web Page · Settings · Train · Live ·
Dreams · Diary · Models · My Host — Alyshia's original nine in order,
plus Models (added for V1) before My Host
(`SECTIONS` in `src/lib.rs`, served at `GET /api/sections`).

## Models (sideloaded GGUF)

- `GET /api/models[?ram_bytes=N]` [auth] lists the models dir: qq
  registry entries (`<models>/<name>/model.txt` manifest + file, the
  `qq model add/pull` layout) and loose `.gguf` / `.gguf.quChunk`
  files dropped in directly (labelled "no manifest"). A manifest
  `file=` that escapes its entry folder is rejected, never followed.
- `POST /api/models/check` [auth] `{"path":"…/model.gguf","ram_bytes":N}`
  checks one file before sideloading (absolute path, or relative to
  the data dir; `.gguf` regular files only).
- Both show GGUF **header facts** (version, architecture/name, ctx /
  dim / layers / heads, vocab + merges counts, tensor count/types,
  total params) parsed seek-based in `src/models.rs`: vocab arrays
  are counted and skipped, weights are never read, counts/lengths
  are bounded against corrupt/hostile files. Compressed `.quChunk`
  entries are listed with header facts honestly absent until qq
  decompresses them.
- **Fit assessment** `Ok` / `Tight` / `TooMuch` (or `Unknown` when
  RAM is unknown — never guessed): estimated runtime bytes vs the
  RAM budget (host `/proc/meminfo` available-else-total, or the
  `ram_bytes` override for the target device); Ok ≤ 60% of budget,
  Tight ≤ 90%. The estimate is for Qumi's qq runner, which
  dequantizes weights to f32, so a big quantized model can be
  TooMuch here even if a mmap-style runner elsewhere could fit the
  stored file — the response `reasons` say which estimate dominated.
  `qq_runnable` + `qq_reasons` mirror qq's tiny-llama caps (llama,
  dim ≤ 1024, layers ≤ 32, vocab ≤ 65536, params ≤ 48M, supported
  tensor types). Listing/checking only: no download, select, or run
  from the dashboard.

## File send / receive

- `POST /api/files/upload?path=rel` (raw body, 64 MiB max)
- `GET /api/files/download?path=rel`
- `GET /api/files` lists the share folder

All need the `X-Qumi-Token` header (or `Authorization: Bearer …`). Paths
are traversal-proofed: absolute paths, `..`, NUL and symlink escapes out of
the share folder are rejected (`safe_join`, unit-tested). The token is
never accepted in a URL (URLs end up in logs/history).

## Device control — honest scaffold

- `GET /api/stream/ffmpeg-command?platform=linux-x11|windows|macos|…`
  builds the exact ffmpeg argv (never a shell string, so no injection).
- `GET /api/stream/screen` returns **501**: the dashboard does not capture
  screens itself. The host runs the ffmpeg command only with the OS
  screen-capture permission the user grants. Wayland needs the compositor
  portal; Android needs MediaProjection consent in an app (or scrcpy) —
  Termux ffmpeg cannot grab an Android screen, and **no permission bypass
  exists or will be added**.
- Device registry (`/api/devices`) is presence + file transfer today;
  remote input/control hooks are future work behind the same token +
  per-device consent design, not silently enabled.

### Hosting from Termux

See `TERMUX_HOSTING` in `src/lib.rs` (also shown in My Host): install
Termux from F-Droid, `pkg install rust ffmpeg nodejs`, build, run with a
token, `termux-wake-lock` so Android doesn't kill it. Termux cannot grant
screen/SMS/etc. permissions — those stay with the Android app and the
user's explicit Android choices.

## Bundled tools choice

Settings → bundled tools: **bundled** (ffmpeg/browser/node shipped with
Qumi, bigger install, offline), **termux** (`pkg install ffmpeg nodejs`,
browser = the Android browser), or **system** (host PATH). The choice is
the user's, stored in config, and only changes where tool paths resolve
(`ToolsChoice::tool_path`). Nothing is downloaded silently either way.

## libqq-env.so — tiny Linux env (design + scaffold)

A small Linux userland the dashboard *can* install for tools — with hard
rules from Alyshia's plan:

- **Not bundled by default.** Not downloaded on install, not on first run.
- **Off by default** (`env_installer_enabled=false`); the user enables it
  in Settings and confirms the exact URL (`env_install_gate`).
- **Official mirrors only**, https only, host allowlist enforced in code:
  Alpine → `dl-cdn.alpinelinux.org`, TinyCore → `tinycorelinux.net`.
  Lookalike hosts and http are rejected (unit-tested).
- **Checksum before unpack**: Alpine publishes `.sha256` next to the
  minirootfs; `verify_sha256` (self-contained SHA-256, known-vector
  tested) must pass or the download is refused. TinyCore only publishes
  MD5 upstream — labelled weaker; Alpine is the recommended default.
- `GET /api/env/plan?distro=alpine&arch=aarch64&version=3.22.2` returns
  the plan (URL + checksum URL) and downloads **nothing**. The actual
  fetch/unpack step is host work (std Rust has no TLS); it must reuse
  this plan + verification, never a hand-typed URL.
- **Display access**: the env gets no display by magic. On desktop it can
  use the host's X11/Wayland only if the user shares it (Xauthority /
  Wayland socket — user decision, documented, off by default). On Android
  there is no display server to share; GUI tools in the env would need a
  VNC/X server app the user installs and starts (e.g. Termux:X11), again
  the user's explicit choice. The dashboard itself is a web page, so it
  needs no display access at all.

## Library naming (cdylib)

Package/service name: **`libqq-dashboard`**. Rust crate names can't contain
a hyphen, so the lib target is `qq_dashboard` (`crate-type = ["cdylib",
"rlib"]`), producing `libqq_dashboard.so` (Linux/Android),
`libqq_dashboard.dylib` (macOS), `qq_dashboard.dll` (Windows). If a release
needs the exact file name `libqq-dashboard.so`, rename the artifact at
packaging time — don't rename the crate. FFI exports today:
`qq_dashboard_default_port()`, `qq_dashboard_section_count()`; starting the
service in-process via FFI is future work (run the binary for now).

## Tests

`cargo test` — auth fail-closed, traversal rejection, upload/download
round-trip, SHA-256 vectors, mirror allowlist, env gate, ffmpeg argv
safety, config round-trip without token leak, honest 501 scaffold.

## Update 2026-12-26 (AREA C): chat, queues, env install, WebTek client

- **Chat to her**: `POST /api/chat` and streaming `POST /api/chat/stream`
  proxy to the qq host (`--qq-endpoint`, default `http://127.0.0.1:7777`;
  token via `QUMI_QQ_TOKEN` env, sent as `X-Qq-Token`). NDJSON
  think/token/done lines relay live, unbuffered. Live section has the
  chat UI. No host = honest 502, never a fake reply.
- **Device commands**: `POST /api/commands` queues ping/notify/open_url/
  sync_files/stream_request for a named device; the device polls
  `POST /api/commands/claim` and acks via `/api/commands/ack` (only the
  claimer may ack). Nothing is pushed or force-run.
- **Workload sharing**: `POST /api/jobs` (train_text/hash_text/echo),
  any device claims/acks. Queues persist in `<data_dir>/queues.tsv`;
  claimed-but-unacked work requeues on restart.
- **Training management**: `GET /api/train/inbox`, `POST
  /api/train/forward` (sends inbox to qq `/api/train`, clears only on
  success; qq caps/429 relayed), `GET /api/train/status`, `POST
  /api/train/cancel`.
- **Statistics graphs**: real counts in `/api/stats`, sampled history at
  `/api/stats/history`, SVG bars at `/api/stats.svg`, canvas graph in UI.
- **Screen stream**: consent switch (Settings, off by default) +
  explicit `consent:true` start spawns host ffmpeg (argv, MJPEG to
  stdout); `GET /api/stream/screen` relays `multipart/x-mixed-replace`
  to the Live viewer (JS frame parser, token header). Wayland/Android
  still refused with the honest OS-consent explanation. Capture on a
  real display is untested in this environment (no display).
- **libqq-env real install**: `POST /api/env/install` (gate + confirm
  exact URL) downloads via curl/wget (https, official mirror only, no
  redirects), verifies SHA-256 against the mirror checksum, lists the
  archive and refuses absolute/`..`/through-symlink entries, unpacks to
  staging, renames into `<data_dir>/env/`. Proven live 2026-12-26 with
  Alpine 3.22.2 x86_64 (3,657,952 bytes, sha256 verified, 520 entries).
  TinyCore refused by the installer (MD5-only upstream; plan remains).
  `GET /api/env/status` reports installs + VNC/X11/Termux:X11 display
  instructions. `GET /api/tools` detects ffmpeg/node/browser per the
  tools choice, with versions.
- **WebTek client**: `src/webtek.rs` — real API client (me/devices/
  register/sync plan/merge-asked-first), https-required (curl transport,
  token via stdin config, env `QUMI_WEBTEK_TOKEN`), local manifest
  hashing + diff (conflicts keep both), offline mock-transport tests.
  No WebTek server exists yet; endpoints answer honestly until it does.

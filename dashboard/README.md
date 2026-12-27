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
(the only folder files can be sent to/from), `--tools system|termux|bundled`.
Config file via `QUMI_DASH_CONFIG=path` (`key=value` lines; token still
comes from the environment so it never sits in a file we write back).

## Sections

Connected Devices · Statistics · Web Page · Settings · Train · Live ·
Dreams · Diary · My Host — exactly Alyshia's list, in that order
(`SECTIONS` in `src/lib.rs`, served at `GET /api/sections`).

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

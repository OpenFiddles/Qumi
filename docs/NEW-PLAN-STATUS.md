# Qumi new plan (Dec 26) — status map

Source: Alyshia's Dec 26 PDF plan, explicit go-ahead. This document maps
the items in the **dashboard / dataset / docs** slice (implemented here)
plus the safety decisions that cut across the whole plan. Items owned by
the parallel `qq/` and `android/` work are listed as **owned elsewhere —
verify there**; this doc does not certify them. Qumi is she/her throughout.

Statuses: **done** (built + tested here) · **scaffold** (real code/shape,
honestly not the finished thing) · **blocked** (needs a decision, device,
or other work) · **impossible** (platform/physics says no) · **skipped**
(deliberate no, with rationale).

## Dashboard as a separate service — `dashboard/`

| Item | Status | Notes |
|---|---|---|
| Dashboard separate from the app, own service | **done** | `dashboard/` std-only Rust crate `libqq-dashboard`; binary 417 KB, cdylib `libqq_dashboard.so` 311 KB (Linux x86_64 release, measured 2026-12-26). HTML/JS/CSS allowed here (`static/`, embedded). |
| cdylib naming | **done** | Package `libqq-dashboard`, lib target `qq_dashboard` (hyphens illegal in crate names) → `libqq_dashboard.so`/`.dylib`/`qq_dashboard.dll`; rename artifact to `libqq-dashboard.so` at packaging if exact name needed. Documented in `dashboard/README.md`. FFI exports: port + section count; in-process FFI start is future work. |
| Sections: Connected Devices / Statistics / Web Page / Settings / Train / Live / Dreams / Diary / My Host | **done** | Exactly those nine, in order, nav + one panel each; `GET /api/sections` serves the list (unit-tested). Statistics shows real counts (devices, shared files/bytes, train inbox) with bars — not brain internals, which are qq's to expose. |
| Talk to her / chat from dashboard | **blocked (here)** | Needs qq host chat endpoint shape confirmed (open question since Dec 25). Dashboard Train queues text to `train-inbox.txt`; it does not fake replies. No scripted personality anywhere. |
| File send/receive over network | **done** | `POST /api/files/upload`, `GET /api/files/download`, `GET /api/files`; token auth (`X-Qumi-Token`/Bearer, constant-time compare, fail-closed with no token, token never in URL), 64 MiB cap, path-traversal + symlink-escape rejection. Unit-tested incl. round-trip; smoke-tested live (401 without token, upload→download byte-identical). LAN use = `--bind 0.0.0.0` + long token, warned in README/help. |
| Device registry / connected devices | **done (presence)** | Register + list with last-seen. Remote *control* (input, app launching) is **scaffold/blocked**: needs per-device consent design; not silently enabled. |
| Screen streaming / device control hooks | **scaffold** | `GET /api/stream/ffmpeg-command` builds exact ffmpeg argv (x11grab/gdigrab/avfoundation; never a shell string). `GET /api/stream/screen` returns honest **501**. Wayland needs compositor portal; Android needs MediaProjection consent or scrcpy — Termux ffmpeg cannot grab an Android screen. See permission safety below. |
| Termux hosting | **done (docs)** | Step-by-step in `dashboard/README.md` + `TERMUX_HOSTING` shown in My Host: F-Droid Termux, `pkg install rust ffmpeg nodejs`, build, token, wake-lock. Untested on Alyshia's TCL in this slice — verify on device. |
| Bundled tools choice (ffmpeg/browser/node vs Termux) | **done** | Settings radio: bundled / termux / system; stored in config, only changes tool-path resolution, nothing downloads silently. Browser under Termux = the Android browser (labelled). |
| `libqq-env.so` tiny Linux env installer | **scaffold** | Design + code: **not bundled by default, off by default**, explicit enable + confirm exact URL (`env_install_gate`), official mirrors only with https host allowlist (Alpine `dl-cdn.alpinelinux.org`, TinyCore `tinycorelinux.net`; lookalikes/http rejected, unit-tested), SHA-256 verification before unpack (self-contained SHA-256, known-vector tested; TinyCore MD5-only upstream labelled weaker). `GET /api/env/plan` returns plan, downloads nothing. Actual fetch/unpack is host work (std Rust has no TLS) and must reuse plan+verify. |
| Dashboard display access for the env | **scaffold (docs)** | No display by magic: desktop X11/Wayland only if user shares socket/authority (off by default); Android needs a user-installed VNC/Termux:X11. Dashboard page itself needs no display. |
| Workload sharing between devices | **blocked** | Protocol design (what work, trust, merge) not in this slice; presence + file transfer are the honest first step. Sync/merge rules stay as in WEBTEK.md (asked-first, diffed). |

Tests: `cargo test` in `dashboard/` — **11/11 pass** (auth fail-closed,
traversal, upload/download round-trip, SHA-256 vectors, mirror allowlist,
env gate, ffmpeg argv safety, config without token leak, 501 scaffold).

## Huge training dataset — `dataset/` + archive

| Item | Status | Notes |
|---|---|---|
| Huge Y/N + English/definitions + math dataset | **done** | **42,343 unique lines**: english 8,870 · math 15,070 · yes/no 7,629 · conversation 3,165 · facts 534 · reasoning 7,075. Plus `corpus.txt` (Train option A) and `pairs.txt` 12,569 pairs (option B). Deterministic generator, deduped, manifest with SHA-256s. |
| Provenance / no scraping | **done** | Hand-written tables (584 definitions, ~130 facts, templates) + deterministic computation/expansion only. Nothing scraped or copied; no robots/terms risk. |
| Licence | **done** | CC0-1.0 for generated output; generator code public (OpenFiddles promise). |
| Archive for Alyshia | **done** | `~/workspace/your_files/qumi-dataset-2026-12-26.tar.gz` (1.4 MB compressed, ~11 MB unpacked) + `qumi-dataset-README.md` beside it; README inside too. |
| Train instructions (option A/B, HF) | **done** | `dataset/README.md`: option A corpus, option B pairs, yes/no-first order, RAM rule, HF licence-check guidance (public datasets tokenless, gated only with user-pasted token, prefer CC0/CC-BY/Apache/MIT). Exact qq flag spelling owned by `qq/` — README says check `qq train --help` rather than inventing flags. |
| "Huge" honesty | **scaffold-scale** | 42k lines is huge vs the Dec 25 starters (98/136/589) and right for a near-blank learner; it is **not** a frontier corpus. Growth path: add vocab/facts/templates, plus licensed HF data later. |

## 200M-parameter model — scheduled tonight in Muse environment (not skipped)

Update Dec 26 evening: Alyshia said the 200M-param training can use the
Muse environment and scheduled it for tonight (~10:38 PM CST,
cron `qumi-200m-train-tonight`). It was NOT trained in this build run.
Honest limits remain below: Muse VM is shared ~1.5 CPU cores, so a
true 200M-param training run will be slow/partial and must report real
steps/loss/params achieved, never claim 200M trained if it was not.
Original skip rationale kept for the record:

**Status: skipped (not now), revisit criteria below.** Rationale:

1. **Device reality.** Target is Alyshia's TCL-class phone with minimum
   RAM/CPU. 200M params ≈ 400 MB at fp16 / 200 MB at int8 / 100 MB at
   int4 for weights alone, before activations, brain, and Android. The
   plan's own rule — training ≤40% of current RAM or cancelled — would
   cancel it on the target device.
2. **Training data.** 42k lines (~3 MB of text) cannot train 200M
   parameters into anything but memorisation. Big models train on
   billions of tokens; pretending otherwise would be fake progress.
3. **Compute/heat/battery.** Training (not just running) 200M params on a
   phone is days of hot, throttled compute for a worse result than the
   staged growth path (600k → … → larger only where RAM allows).
4. **Size budget.** The ~15 MB app budget forbids bundling it; as user
   data it is a 100–400 MB download most users cannot store/run.
5. **Better route exists.** Load an existing open-weight model (GGUF /
   HF pull, already in the plan) for big-model ability, and let Qumi's
   own brain grow staged. Her identity/learning is the point, not raw
   parameter count.

Revisit when: a host device with ≥8 GB RAM is the target, a licensed
corpus of ≥100M tokens is chosen, and Alyshia says go. Until then,
growth stays staged and honest.

## Permission safety — never bypass

**Status: hard rule, implemented where this slice touches it.**

- Qumi **never bypasses OS permissions**: no exploits, no accessibility
  abuse, no silent screen/SMS/call-log/health access, no pretending a
  toggle grants what Android/iOS refused. If the OS says no, the UI says
  so (see PERMISSIONS.md "impossible" labels).
- Everything sensitive is **off by default, warned, user's decision**;
  training use of permitted data only while asleep or forced.
- Screen capture only via OS consent (MediaProjection / portal /
  avfoundation permission). The dashboard's ffmpeg scaffold runs on the
  host, by the user, with that consent — it is not a capture backdoor.
- Termux is detected before offering Termux features; Termux grants no
  app permissions and the docs say so.
- Dashboard API is token-guarded and fail-closed; LAN exposure is an
  explicit `--bind 0.0.0.0` choice with a long token. Unofficial-build
  warning ("could be spies; your choice, your responsibility") stays in
  first-run/permissions UI per PERMISSIONS.md.
- Tokens (dashboard, HF) are never logged, never in URLs, never written
  back to config files by our code.

## Age-gated body tracking

**Status: gated design — off for minors, off by default for everyone.**

- Any body/health tracking (weight, cycle, heart, sleep-body metrics
  beyond device stats) is **age-gated to adults (18+)**, off by default,
  opt-in per data type, with the sensitive-permission warning. For
  under-18 accounts it is not offered at all — no toggle, no collection,
  no training on body data. Alyshia herself is 15: Qumi does not track
  her body, full stop.
- Age gate is a **self-declared gate, not identity verification**: we do
  not collect ID documents (that would create a worse privacy risk).
  Honest label: a determined minor could lie to a self-declared gate;
  the mitigation is default-off + no body data leaving the device +
  guardian-visible settings, not surveillance.
- Body data, when an adult enables it, stays local, is deletable
  (delete stops collection; already-trained weights cannot be
  untrained — say so honestly), and is never sold/shared. Health
  platform rules (Health Connect / HealthKit consent sheets) still
  apply on top.
- Implementation of the gate UI/storage is owned by `android/`/`qq/`;
  this doc is the rule they must implement. **Not certified here.**

## Owned elsewhere / carryover (verify in those trees)

| Item | Status |
|---|---|
| qq brain/training/model loading (GGUF, HF, epochs, RAM guard) | owned by `qq/` — not certified here |
| Android UI/permissions/background training | owned by `android/` — not certified here |
| iOS/desktop scaffolds, Liquid Glass, App Store | scaffold (Dec 25 status); Apple lowest priority; HomePod **impossible** as an app |
| WebTek account integration | scaffold/plan only, deliberately last (WEBTEK.md) |
| Cut-off PDF sentence "Android has…" | **blocked** — still needs Alyshia's completion |
| Q-eye icon art | **blocked** — her art first, no generated substitute |
| Bare-metal / on-TCL verification of dashboard + dataset training | **blocked** — needs device run; nothing here claims it |

## Open questions for Alyshia

1. Dashboard chat endpoint: confirm qq's shape so the dashboard can talk
   to her directly (Train queue works today).
2. First HF dataset to evaluate (licence-checked) once the starter set
   is trained — or grow the hand-written tables first?
3. Alpine version pin for libqq-env (plan defaults 3.22.2/aarch64 —
   confirm against the mirror at enable time; checksum still enforced).
4. Device-control consent design: which controls (if any) beyond file
   transfer + screen-view scaffold do you want, per device?

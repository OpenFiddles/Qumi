# Qumi PDF plan — status map

Source: Alyshia's PDF "More Features and Stuff planned for Qumi"
(confirmed by her 2026-12-25: "Yes, that's my PDF, go ahead
building/testing/pushing Qumi on main").

**How to read this:** statuses are **done / scaffold / blocked /
impossible**. This scaffold tree (`ios/`, `desktop/`, `.github/workflows/`,
these docs) claims **nothing as done by itself** except the small tested
desktop stub. Items owned by `qq/` or `android/` are marked with where
they live and must be verified in those trees — this document does not
certify them. "Scaffold" means code/UI shape exists but is untested or
not wired to the real brain/server. Qumi is she/her throughout.

## Implementation update — 2026-12-25 (same day, verified in-tree)

Landed in qq/ + android/ this run (qq 116 tests, desktop 3 tests, APK
2.3 MB debug v0.7.0, phone untested): LAN bind 0.0.0.0 with token +
/dashboard sidebar/statistics SVG/appearance/sleep visuals/dream list/
think-token collapsible/spring chat bar/Train A+B tabs; qq.agent layout
(QQ.md, cache/tmp, short/long mem, .quMine/.quMap/.quFavorites);
datasets as data files (Y/N 98, English 136, math 589 — starter subsets,
not yet "huge"); epochs + 40% RAM guard + background temp + consent
scrape; GGUF parser + HF pull + .quChunk compress (full llama inference
NOT implemented, labelled); qq doctor/stats warning; Q ANSI icon;
portable qq.data/. Android: file-scan all-access bug fixed, native
drawer + Material You dynamic accent + light/dark, Q-eye adaptive icon,
sensitive permissions declared off-by-default with warnings (stubs where
noted), LAN dashboard URL. Still scaffold/blocked: iOS compile (CI),
desktop egui UI, Material 3 Compose rewrite, WebTek (last), App Store/
HomePod, libqq-minimum build, workload sharing beyond presence.

## Features

| PDF item | Status | Notes |
|---|---|---|
| Sidebar with recent chats (CLI: session id); move away from HTML/JS/CSS in WebView | scaffold | iOS sidebar in `ios/.../ContentView.swift` (empty until host endpoints exist). CLI/Android sidebars belong to `qq/`/`android/` — verify there. |
| Menu to create/access QBit chat histories | scaffold | iOS QBits sidebar section (empty state, opt-in note). Creation/history logic is host/qq work, not built here. QBits stay opt-in only. |
| Dedicated temp directory (in-app or OS temp) for long background operations | scaffold | Desktop stub creates `qq.data/tmp/`. Android/qq temp handling to verify in those trees. |
| Train like big models, less overhead, not complicated | blocked | Needs qq training design (epochs etc. below). No training code in this tree; do not fake it. |
| Load open-weight models (e.g. GPT-OSS), chunk uncompress/recompress quickly, user chooses download+compress or not | blocked | Big qq feature; storage/RAM implications vs 15 MB app budget (models are user data, not app size — see SIZE-BUDGET). Needs design + Alyshia's call on first supported model. |
| Pull from Hugging Face without token (token only if user inputs one for locked models) | blocked | Depends on model-loading above. Token handling must never store/log the user's token. |
| Train option B: user/Qumi expected-reply pairs, tabbed sections in Train tab (option A = paste huge text) | blocked | UI belongs in Android/dashboard/qq TUI; not in this tree. No scripted personality: pairs are training data she learns from, not canned lines. |
| Load .gguf files; "llama.rs (from llama.cpp)" | blocked | Note PDF says ".guff" — assumed GGUF. Binding llama.cpp is a large native dependency; size/licence/build impact must be measured before committing. |
| New UI refresh, nothing cluttered | scaffold | iOS layout + desktop plan follow it; Android/dashboard refresh is in those trees. |
| Appearance: Material You or chosen accent colour | scaffold | iOS accent picker (no Material You on Apple). Android Material You in `android/`. |
| Appearance: light/dark mode | scaffold | iOS light/dark/system implemented in scaffold code, uncompiled/unseen. |
| Backwards compatibility with older Android/OSes, modern look as far down as possible | scaffold | iOS material fallback below iOS 26; Android WebView fallback below Material 3 (android tree); libqq-minimum below Android 10 (below). |
| No bunch of sub-projects: just qq/, android/, ios/ (+ desktop/docs/CI per later items) | scaffold | This tree adds only `ios/`, `desktop/`, `.github/workflows/`, `docs/` at repo root. |
| ~15 MB minimum compiled size (.apk/.exe/.ipa); ask Alyshia before expanding | scaffold | Budget + measurement plan in SIZE-BUDGET.md. Nothing measured yet for ios/desktop GUI. |
| More libraries than libqq.so if needed | scaffold | Allowed by plan; each addition must be justified against size budget. |
| Material UI 3 on Android versions that support it, not WebView; WebView fallback on older Android | blocked (here) | Owned by `android/`; verify there. Not touched by this tree. |
| Liquid Glass on Apple devices that support it | scaffold | `ios/.../Glass.swift`: `glassEffect` behind iOS/macOS/tvOS/watchOS/visionOS 26 availability + compiler guard, material fallback. **Uncompiled** — no Mac in the writing environment; CI is first check. Glass never on Android/desktop. |
| All Apple line-ups: iOS, macOS, HomePod, Apple TV, … (Apple lowest priority) | scaffold / impossible | iOS/iPadOS/macOS/tvOS/watchOS declared; visionOS pending SDK confirmation; **HomePod impossible as an app** (no third-party app installs) — see COMPATIBILITY.md. |
| Cleaner dreaming menu: idle→sleep by stats, dreams list collapsible with pieces + how well her brain did; waking interrupts, mood may drop depending on training | blocked | Needs qq sleep/dream state + host API. iOS has only a labelled sleep-look preview toggle. Mood behaviour must come from her training, not scripted lines. |
| Cleaner live view | blocked | Needs definition + qq/dashboard work. |
| WebTek integration (OpenFiddles account), last thing | scaffold (plan only) | WEBTEK.md. Not implemented, deliberately last. |
| Desktop app (Windows/macOS): portable or installer; portable sets up `/qq.data/` beside .exe/app; advanced Rust UI library, not Liquid Glass | scaffold | `desktop/`: std-only stub creates `qq.data/` beside exe (tested); egui chosen + justified, feature-gated, GUI not built; installer notes only. |
| Server does more: local server `/dashboard` full dashboard, talk to her, share workload between connected devices | blocked (here) | qq server work. Desktop stub only probes `GET /dashboard`. Workload sharing needs protocol design. |
| Dashboard sidebar: Connected Devices, Statistics, Web Page, Settings | blocked (here) | qq/dashboard work; layout recorded in desktop README + here. |
| Dashboard statistics: detailed bar graphs etc., clean/neat | blocked (here) | qq/dashboard work. |
| Webpages can be built in Rust | scaffold | Noted as allowed approach for dashboard; no page built here. |
| More permissions: notifications, replace Google assistant, screen content, Termux commands (detect Termux first), health, call logs, SMS read/write/premium, admin app, location | scaffold | PERMISSIONS.md maps each per-platform; iOS screen lists them off-by-default with impossible-on-iOS labels. Android implementation in `android/`. |
| Warn: don't install unofficial versions, could be spies; your choice/responsibility | scaffold | Warning text in iOS Permissions + PERMISSIONS.md + desktop README. Must also land in Android/dashboard first-run. |
| She trains using available permissions, only asleep or forced | blocked | qq policy + enforcement; recorded in PERMISSIONS.md as a hard rule. |
| Reasoning only via `<|think_s>`/`<|think_e>`, train weights to detect when; chat UI shows it collapsible | scaffold | iOS chat parses and collapses think blocks. Training her to emit them is qq work. |
| Big-corp-style training allowed; Android sideload background scraping/training, epochs, grow 600k→600m→1b, ≤40% current RAM or cancelled | blocked | qq/Android work; RAM rule recorded in COMPATIBILITY.md. Scraping needs care (robots/ToS, user consent) — design before code. |
| (PDF sentence cuts off: "Android has…") | blocked | Incomplete in source; ask Alyshia what followed. |

## What needs to be fixed

| PDF item | Status | Notes |
|---|---|---|
| Server hosts only on host device, should host to all addresses (reported from Android) | blocked (here) | qq/Android server bind fix (`0.0.0.0` vs loopback) + LAN security warning. Verify in those trees; not touched here. |
| Android file scan with full access still says "pick a folder to train from" | blocked (here) | Android storage-access bug; owned by `android/`. |
| Chat UI layout mess; focus animation, esp. small screens; input expands when focused, collapses to button showing others when not | scaffold | iOS input expands on focus with spring animation. Android/dashboard fix in those trees. |

## What not to do

| PDF item | Status | Notes |
|---|---|---|
| No slop UI; minimal theme: Material 3 (Android), Liquid Glass (iOS/macOS/watchOS/tvOS/visionOS) | scaffold | Followed in ios scaffold; desktop/Android solid Ember / Material 3 respectively. |
| Animation everywhere, math-based, nothing stiff, no generic/stock pivoted animation | scaffold | Spring animations in iOS scaffold; egui immediate-mode chosen partly for per-frame math easing on desktop. |
| No baked-in code logic; all dynamic, e.g. simple datasets | scaffold | Honoured here: no scripted replies, no seeded fake chats; initial data is datasets (below), not code. |

## Visuals

| PDF item | Status | Notes |
|---|---|---|
| Sleep chat UI: purple/blue gradient blobs + stars, buttons change colour | scaffold | iOS sleep-preview background (gradient + deterministic star field). Real state must come from host. "Blobs" not yet drawn. |
| App icon: letter Q with circle/eye pupil inside; maskable Android icon; default icons for all apps; ANSI art too | blocked | Needs Alyshia's art/design first (her art is canonical). No icon generated here. |
| Solid Ember default; glass desktop-builds-only-if-user-enables (standing correction) vs PDF Liquid Glass on Apple | scaffold | Reconciled as: Liquid Glass only on Apple OS versions supporting it, never Android/desktop/phone. Flagged for Alyshia if she meant otherwise. |

## Files

| PDF item | Status | Notes |
|---|---|---|
| `.quMine`, `.quMap`, `.quFavorites` | blocked | qq data-format work; names recorded here so they are not lost. |
| `/qq.agent/system/prompt/QQ.md` system prompt, changeable in chat UI | scaffold | Desktop stub creates `qq.agent/system/prompt/`; editing UI not built. |
| `/qq.agent/cache/` | scaffold | Directory created by desktop stub; cache policy is qq work. |
| `/qq.agent/brain/short_mem/` UUID markdown, 5 active or divided by storage | scaffold | Directory only; memory logic is qq. |
| `/qq.agent/brain/long_mem/` files named by Qumi, markdown | scaffold | Directory only; naming must be hers, not scripted. |

## Allowed initial data

| PDF item | Status | Notes |
|---|---|---|
| Huge Y/N dataset (weights + `/qq.agent/knowledge/Y_N.quKnowledge`), not baked into code | blocked (here) | qq/dataset work; desktop stub creates `qq.agent/knowledge/`. |
| Huge basic-English/definitions dataset | blocked | Dataset sourcing/licence + size (user data vs app budget) to decide. |
| Huge basic-math expressions dataset | blocked | Same as above. |

## Compatibility support

| PDF item | Status | Notes |
|---|---|---|
| Android: every permission possible, sensitive warned + user's decision; old→new hardware; target TCL K33, minimum RAM/CPU | blocked (here) | `android/` + COMPATIBILITY.md rules. |
| Connect to host server (Linux/Android/whatever); connected ⇒ no local phone AI unless hosting; can run on-device without server; server frees device | scaffold | iOS client assumes host; Android/qq behaviour to verify. |
| Server syncs .neurons/files; ask to merge device→server; diff + merge like git commits/branches | scaffold | iOS Sync stub (disabled buttons, honest text); protocol in WEBTEK.md. Not implemented. |
| iOS: every permission possible, sensitive warned; Liquid Glass by version; iPad+iPhone; connect, cannot host (Apple TOS); eventually App Store; sync/merge | scaffold | `ios/` scaffold + README. App Store needs developer-account decisions. |
| macOS: every permission, sensitive in hidden menu off by default; host/connect/take load; train in bg while talking; RAM 80% cap, swap above, breakable in settings; talk+train 40%/40% | scaffold | Rules in COMPATIBILITY.md; desktop README. Not enforced by any code here. |
| Windows: same as macOS, sensitive menu not hidden, beside regular permissions | scaffold | Same as above. |
| Linux: same as Windows | scaffold | Same as above. |
| CLI: all features except GUI; TUI good | blocked (here) | `qq/` work; verify there. |
| Android <10: 3 MB `libqq-minimum.so` (current libqq becomes minimum, updated) | blocked (here) | qq/Android build work; rule in COMPATIBILITY.md. 3 MB is a target, unmeasured here. |

## CI (implied by PDF: GitHub Actions builds ios on macOS runners)

| Item | Status | Notes |
|---|---|---|
| `.github/workflows/qumi-apple.yml` | scaffold | macOS runner, `swift build` + unsigned iOS Simulator build. No secrets/signing. |
| `.github/workflows/qumi-desktop.yml` | scaffold | Windows/macOS/Linux matrix, test+release build, size report, unsigned artifacts. |
| `.github/workflows/qumi-android.yml` | scaffold | JDK 17 + Gradle wrapper `assembleDebug`, size report. Fails honestly if `android/gradlew` missing. |
| `.github/workflows/qq-ci.yml` | scaffold | `cargo test` + release size report for `qq/`. |

## Open questions for Alyshia

1. The cut-off sentence "Android has…" — what followed?
2. ".guff" = GGUF? And is llama.cpp binding worth its size, or native Rust
   inference only?
3. First open-weight model to support (size vs phone RAM)?
4. Icon art: will you draw the Q-eye, or should a placeholder be made?
5. Dashboard port + host chat endpoint shape (iOS scaffold assumes
   `POST /chat {"message"} → {"reply"}` — confirm against real qq).

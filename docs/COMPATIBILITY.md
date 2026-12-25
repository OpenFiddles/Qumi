# Qumi compatibility — old to new, honest limits

PDF: "Backwards compatibility with older android and oses. UI may look
uglier or whatever, but try to keep the modern look as we downgrade to the
minimum version of OSes we can." And: "work on all hardware from old to
new… targeting my TCL K33, but RAM, and CPU should be at a minimum."

## Android

| Range | UI | Brain library | Notes |
|---|---|---|---|
| Material 3-capable Android | **Material UI 3** (not WebView) — PDF decision even if heavier | `libqq.so` (full) | Appearance: Material You / chosen accent, light/dark. |
| Older Android without Material 3 | WebView fallback, same layout as far as possible | `libqq.so` | Modern look degraded gracefully, not a different app. |
| **Below Android 10** | WebView fallback | **`libqq-minimum.so`, ~3 MB target** — the current libqq becomes the minimum (updated), because full libqq will grow too big | Minimum features must still be real Qumi (she/her, learns from Y/N seeds), not a fake shell. 3 MB is a target, unmeasured in this tree. |

- Target device: Alyshia's TCL K33; minimum RAM/CPU assumed, other
  devices as possible.
- Hosting: Android can host the server (bind all addresses — the PDF fix
  — with a LAN-exposure warning), connect to a host, or run on-device
  with no server. Connected to a host ⇒ local phone AI not used unless
  the phone is the host.
- **RAM rule (training):** use at most **40% of current RAM**; anything
  more gets cancelled (PDF). Applies to big-model-style training,
  background scraping/training epochs, and model growth
  (600k → 600m → 1b) — growth stops where the device's RAM says stop.

## Apple (lowest priority)

| Platform | Scaffold floor | Liquid Glass | Host server? |
|---|---|---|---|
| iPhone/iPad (iOS/iPadOS) | iOS 16 | iOS 26+ only; material fallback below | **No** — connect only, Apple TOS safety (PDF) |
| macOS | macOS 13 | macOS 26+ only; material fallback below | Yes (via desktop/qq build) |
| Apple TV (tvOS) | tvOS 16 declared | tvOS 26+ | No (client) |
| Apple Watch (watchOS) | watchOS 9 declared | watchOS 26+ | No (client) |
| Vision Pro (visionOS) | not yet declared in Package.swift | visionOS 26+ when enabled | No (client) |
| HomePod | **impossible as an app** | n/a | No |

HomePod honesty: Apple does not allow installing third-party apps on
HomePod. There is no target to build. SiriKit/App Intents from an iPhone
app or AirPlay are not "Qumi on HomePod" and are not promised here.

Liquid Glass rule, reconciled with Alyshia's standing correction: glass
only on Apple devices/OS versions that support it, never on Android
phone, never on desktop. Solid Ember is the default look everywhere else.

Eventually App Store (PDF) — needs Apple Developer account, signing,
privacy review; CI builds unsigned/simulator only until Alyshia decides.

## Desktop (Windows / macOS / Linux)

- Portable (`qq.data/` beside the exe/app) or installer; advanced Rust UI
  (egui, see `desktop/README.md`); solid Ember, **not Liquid Glass**.
- Can host the server, connect to another server, take load off other
  devices, train in background while you talk to her.
- **RAM rules (PDF):** up to **80% of RAM**; above that, swap to storage;
  the limit can be broken in settings. Talking + training together:
  **40% / 40%** split. (Android training stays at the stricter 40% cap
  with cancellation — different rule, do not blur them.)
- Sensitive permissions: macOS hidden menu off-by-default;
  Windows/Linux beside regular permissions (see PERMISSIONS.md).

## CLI

All features except GUI; TUI is good (PDF). Sidebar = session ids.
Owned by `qq/`; not in this scaffold tree.

## Sync across all of the above

Any client can sync with a host; merge is asked-first, diffed, and
git-branch-like (see WEBTEK.md). WebTek account sync is last.

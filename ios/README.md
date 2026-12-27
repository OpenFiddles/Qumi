# Qumi for Apple platforms — SCAFFOLD

**Status: scaffold, untested. Apple is the lowest priority in Alyshia's PDF
plan.** This code was written on Linux with **no macOS available to compile
it** — it has never been built, run in a simulator, or seen on a device.
The first real check is the `qumi-apple` GitHub Actions workflow on a macOS
runner (unsigned / simulator build only, no signing keys in CI). Expect to
fix compile errors from that first run; do not claim "the iOS app works"
until a green CI build *and* a simulator/device run exist.

Qumi is she/her. This app is a **client**: it connects to a host server
where she actually lives (Linux server, Android hosting, or desktop). It
**cannot host the server itself** — per the PDF plan, "can connect to a
server, cannot host it just to be safe with Apple's TOS." There is also no
on-device brain in this scaffold, and no fake/scripted replies: with no
host reachable, chat shows an honest error.

## What's here

- `Package.swift` — SwiftPM package (no checked-in `.xcodeproj`). Shipping
  on the App Store later means wrapping `Sources/Qumi` in a real Xcode app
  target with bundle id, entitlements, privacy manifest, and signing —
  none of which exists yet.
- `Sources/Qumi/QumiApp.swift` — app entry, appearance + accent wiring.
- `Sources/Qumi/ContentView.swift` — sidebar with recent chats and QBits
  (both honestly empty until host endpoints exist), plus Appearance /
  Permissions / Sync destinations. watchOS gets a simple stack instead of
  `NavigationSplitView`.
- `Sources/Qumi/ChatView.swift` — chat against a user-entered host URL,
  input that expands on focus, `<|think_s>…<|think_e>` reasoning shown in a
  collapsible, and a clearly-labelled *sleep preview* toggle showing the
  purple/blue starry sleep look (real sleep state must come from the host).
- `Sources/Qumi/Glass.swift` — Liquid Glass via `glassEffect` behind
  `#available(iOS 26, macOS 26, tvOS 26, watchOS 26, visionOS 26, *)` and a
  `compiler(>=6.2)` guard (the symbol only exists in the Xcode 26 SDK),
  with an `.ultraThinMaterial` fallback on older OS versions. Glass is
  Apple-only and version-gated; it is never used on Android/desktop.
- `Sources/Qumi/AppearanceView.swift` — light/dark/system + accent colour.
- `Sources/Qumi/PermissionsView.swift` — off-by-default toggles with
  sensitive-permission warnings and the unofficial-builds/spy warning.
  Toggles only record the user's choice; they request nothing yet.
  Permissions Apple does not offer apps (read notifications, SMS/call
  logs, replace Siri, screen content, Termux, device admin) are labelled
  impossible on iOS instead of faked.
- `Sources/Qumi/SyncView.swift` — sync/merge UI stub, buttons disabled,
  explaining the git-branch-style merge plan. WebTek sync is last and not
  implemented (see `../docs/WEBTEK.md`).
- `Sources/Qumi/HostClient.swift` — host chat client. **Assumed contract,
  unverified against the real qq server:** `POST {host}/chat` with
  `{"message": "…"}` → `{"reply": "…"}`. Confirm against qq and fix here.

## Platform notes (PDF: "compatible with all line-ups of Apple's products")

| Platform | Scaffold state |
|---|---|
| iPhone / iPad (iOS/iPadOS 16+) | Primary Apple target. Liquid Glass on iOS 26+, material fallback below. |
| macOS 13+ | Same SwiftUI code; `swift build` on the CI macOS runner is the first compile check. macOS *can* host the server (PDF) — but that is the desktop/qq build's job, not this client scaffold. Sensitive permissions on macOS go in a hidden menu, all off by default (PDF) — not yet built here. |
| Apple TV (tvOS 16+) | Declared in `Package.swift`; focus-based UI needs real work and a tvOS simulator check. Untested. |
| Apple Watch (watchOS 9+) | Declared; stack layout instead of sidebar. Chat-only in practice. Untested. |
| Vision Pro (visionOS) | **Not** declared in `Package.swift` yet: needs a confirmed new-enough SDK on the CI runner. The glass availability check already names visionOS 26 so enabling it later is a one-line platform addition plus testing. |
| HomePod | **Impossible as an app.** Apple does not allow installing third-party apps on HomePod; there is no HomePod app target. The only routes are SiriKit/App Intents from an iPhone app or AirPlay audio — neither is a Qumi app on the HomePod, and neither is built here. |

## Building (once on a Mac / in CI)

```sh
cd ios
swift build            # macOS build of the package
xcodebuild -scheme Qumi -destination 'generic/platform=iOS Simulator' \
  CODE_SIGNING_ALLOWED=NO build   # unsigned simulator build, no keys needed
```

No signing identity, provisioning profile, or App Store submission exists.
"Eventually get it on the App Store" (PDF) is a later, separate step that
needs Alyshia's Apple Developer account decisions — not something CI can
or should do silently.

## Size

Counts against the ~15 MB compiled budget (`../docs/SIZE-BUDGET.md`).
A SwiftUI client with no bundled model should be small, but **no size has
been measured** because nothing has compiled yet.

## Update 2026-12-26 (AREA C): real host contract + WebTek client

- **HostClient** now speaks qq's verified contract: `POST
  /api/say/stream` NDJSON (think/token/done) streamed live into the
  chat bubble, `X-Qq-Token` from the **Keychain** (`Keychain.swift`),
  plus `GET /api/sessions`, `/api/qbits`, `/api/stats`. Sidebar loads
  real sessions/QBits. The old assumed `POST /chat` contract is gone.
- **SyncView** is a real plan/diff UI: local SHA-256 manifest
  (CryptoKit), host stats check, WebTek config (URL + Keychain token),
  merge-plan request, asked-first confirmation; conflicts keep both.
  Merge honestly fails until a WebTek server exists.
- **WebTekClient.swift**: same contract as dashboard `webtek.rs`,
  https-required, injectable transport + offline mock.
- **Permissions**: notifications + location toggles fire the real OS
  requests and report the answer; HealthKit/mic/camera not wired yet
  and labelled; impossible-on-iOS list unchanged.
- **App/**: `Info.plist` (local-network + permission strings, ATS
  local-networking only) and `PrivacyInfo.xcprivacy` for the future
  Xcode app target. **Tests/**: offline XCTest target (NDJSON parse,
  diff, WebTek mock) wired in `Package.swift`; `ci/qumi-apple.yml` is
  the workflow template with the `swift test` step for the coordinator
  to adopt into the root workflow (outside this area).
- Still **never compiled here** (no Mac): first proof is the
  qumi-apple CI run. Liquid Glass remains `#available` + compiler-gated.

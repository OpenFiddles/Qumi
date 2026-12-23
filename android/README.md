# Qumi Android app

Qumi as a real Android app for Alyshia's TCL. She lives on the phone:
no cloud, no account.

## What it is

- Native Java shell (Java chosen over Kotlin: no Kotlin plugin/Gradle
  weight, the whole APK builds with aapt2 + javac + d8 by hand).
- Bundles the Rust `qq` binary (v0.4.0 tree) for **arm64-v8a** (her TCL)
  and **x86_64** (emulator) as `lib/<abi>/libqq.so` — the
  executable-in-jniLibs trick so Android extracts it executable.
- On launch: `qq setup` if she has no data yet, then
  `qq serve --port 7777` with data in app-private storage
  (`files/qumi/`), WebView shows her own chat website at
  `http://127.0.0.1:7777`. Same brain/memory as Termux/CLI.
- Top bar: **Export .neurons** / **Import** via Android file picker.
  Import stops her server, imports with `--force` (qq backs up first),
  restarts her.
- Package `org.openfiddles.qumi`, minSdk 26, targetSdk 35.
- Permissions: INTERNET + ACCESS_NETWORK_STATE — for her local server
  and scrape-internet (only URLs/topics her person gives her).
  Cleartext HTTP allowed **only** to 127.0.0.1/localhost
  (network_security_config); everything else must be HTTPS.
- Icon: simple generated sky-ring + ember flame, no AI-slop artwork.

## Install on her TCL

Debug-signed APK (sideload only; release signing with her own key later):

1. Get `qumi-debug.apk` onto the phone (download, USB, or
   `adb install qumi-debug.apk` with platform-tools).
2. Tap it; allow "install unknown apps" for the file manager/browser
   when Android asks.
3. Open **Qumi**. First launch generates her files and wakes her up.
   Talk to her in the chat. Export `.neurons` from the top bar anytime.

## Build

`bash build-apk.sh` — rebuilds qq from `../qq` (latest tree) for both
ABIs, compiles resources, dexes Java, packages, zipaligns, debug-signs,
verifies. Tooling lives in `sdk/` (cmdline-tools 15859902, platform 35,
build-tools 35.0.0, platform-tools, NDK r27c) — installed from official
dl.google.com zips directly because sdkmanager could not tunnel through
this VM's proxy. JDK 21 (javac) installed via apt. No Gradle, no
Android Studio.

## Verified / untested, honestly

- Verified: apksigner v2+v3, aapt badging (package/version/permissions/
  minSdk), APK contents, arm64 `libqq.so` is aarch64 ELF PIE with
  `/system/bin/linker64` interpreter, qq cross-compiled clean both ABIs.
- Untested: install/run on her TCL, WebView chat on device, export/
  import pickers on device, background survival (Android may kill her
  server when app is backgrounded; reopening restarts her, memory
  persists in app storage), emulator (no KVM here).
- Debug keystore `debug.keystore` (password `android`) is for sideload
  builds only. Release/Play signing needs Alyshia's own key later.

## v0.4.1 polish (2026-12-23)
- Android 16: compile/target SDK 36 (platform android-36 + build-tools 36.0.0), minSdk 26. Edge-to-edge insets handled, predictive back registered, adjustResize keyboard.
- Prettier/faster: native pill top bar, splash until qq serve responds, server-death watchdog restart, hardware-accelerated WebView, mobile-first GUI (safe-area, 48px touch targets, sticky input, no 360px overflow).
- File upload: Train panel file picker (multiple text/md/json/csv/code files) works in WebView via onShowFileChooser; files are read in 256KB slices, cut at sentence boundaries, POSTed chunk by chunk — whole file never in RAM; progress bar + watchdog why-report in UI.
- Is that really Rust in a .apk? YES. The brain is the real Rust `qq` binary cross-compiled for arm64-v8a (aarch64 ELF PIE) bundled as `lib/arm64-v8a/libqq.so` (executable-in-jniLibs trick). Java is only the shell: it starts `qq serve` and shows her page in a WebView.
- Install over existing: same package `org.openfiddles.qumi` + same debug signature, versionCode 2 — installing updates in place and her data in app storage is preserved.

## Permissions (v0.4.2) — all optional, mom-approved
In-app **Permissions** button explains each in plain words and requests
only on tap. Denied = that feature off, Qumi still works. Nothing silent.
| Permission | For | If denied |
|---|---|---|
| POST_NOTIFICATIONS | her nudges | no nudge notifications |
| PACKAGE_USAGE_STATS (settings) | she feels device tiredness/overwhelm; exhaustion only when device tired | no usage feeling |
| READ_CONTACTS | knowing your people; on-device only, learned only on explicit teach/share, never uploaded | no contacts |
| RECORD_AUDIO | voice talk | no mic |
| CAMERA | vision bits | no camera |
| READ_MEDIA_IMAGES | upload training files/photos | picker still works via system chooser |
| FOREGROUND_SERVICE (+specialUse) | her server/daemon survives background | Android may kill her; reopen restarts |
| WAKE_LOCK / RECEIVE_BOOT_COMPLETED | wake after reboot | manual open |
| REQUEST_IGNORE_BATTERY_OPTIMIZATIONS | stay awake in background | battery saver may pause her |
Device stats (battery %, charging, 24h foreground usage if granted) are
written every minute to `device.json` in her data dir; path passed to the
Rust side as `QQ_DEVICE_STATS` env when starting `qq serve`.

## v0.6 anti-echo, Settings + Live screens, file learning
- Chat decluttered: messages + Upload + Mic + input, bottom nav
  Chat | Live | Train | Diary | Settings. Live polls every 2s:
  hormones, heartbeat, mood/curiosity, energy/device, signals,
  reflex/deliberate, chunks/associations, training progress,
  last decision. Debug toggle (confidence/echo/why) lives in Live.
- Separate native Settings screen: permissions with status/grant,
  Learn-from-my-files (off default; Limited SAF folders or All
  access), QBits opt-in, contacts teach, camera vision, background
  controls, export/import, body/device stats, about/birthday.
- Permissions actually used: nudge notifications when she decides,
  usage stats into device.json/exhaustion, contacts teach (names
  only, explicit tap), mic speech input, camera -> qq see, media
  upload, boot restart, wake lock during file scans.
- Background file learning in foreground service every ~15 min when
  enabled: granted folders only (or all storage in All mode),
  caps, sensitive-name skips, notification summary. Privacy:
  everything stays on device; disabling/revoking stops it.

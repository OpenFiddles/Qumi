# Qumi Minimum (WebView edition)

The minimum version of Qumi for older/weaker phones: a tiny native
shell (slim bar, no huge header) around qq's complete web UI —
chat, Live, Train, Diary, QBits, dashboard. Full-featured, because
the features live in the bundled Rust `qq` binary; only the shell
is minimal. The maximum/native version is `../android` (Compose
Material 3 / Material You, no WebView).

- Package `org.openfiddles.qumi.minimum` — separate from the main
  app on purpose, so installing Minimum can never overwrite the
  main app's brain. Move her between editions with
  Export/Import `.neurons` in the top bar.
- Server: `qq serve --local` on port 7778 (localhost only, no
  LAN/token — smallest surface for old phones; falls back to
  `--lan` + token capture on qq builds without `--local`).
- Permissions: INTERNET + ACCESS_NETWORK_STATE only. Cleartext
  HTTP only to 127.0.0.1.
- **minSdk 26 floor, honestly:** the Java is API-24-ready, but
  `libqq.so` is built with the API-26 NDK clang, so an APK with
  minSdk 24 would install on Android 7 and then fail to exec her
  brain. Lowering the floor needs the libqq-minimum path: rebuild
  qq with `aarch64-linux-android24-clang`, trim to a small
  `libqq-minimum.so`, then drop minSdk to 24 here. Not done yet —
  needs qq-side work plus an old device/emulator to prove.

## Build

```bash
# needs libqq.so in ../android/app/lib (build main app first)
QUMI_SDK=/path/to/android/sdk bash build-apk.sh
# -> out/qumi-minimum-debug.apk (debug-signed, sideload only)
```

Verified 2026-12-26: APK builds, apksigner v2+v3, badging
`org.openfiddles.qumi.minimum` 0.8.0 (8), minSdk 26, target 36.
Untested on a real old phone.

AREA B (2026-12-26 evening): rotation handled without WebView
reload (configChanges + onConfigurationChanged, status bar hides
in landscape), WebView save/restore state for session restore.
Streaming/bubble/assistant actions live in the main app only —
Minimum stays the tiny WebView shell. Phone-untested.

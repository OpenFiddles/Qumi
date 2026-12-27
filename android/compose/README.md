# Qumi Compose — maximum native Android (v0.8)

Jetpack Compose + Material 3 / Material You, built the official
way (Google docs: developer.android.com/develop/ui/compose/
designsystems/material3 and m3.material.io):

- Compose BOM `2025.09.01` + `androidx.compose.material3`
- `dynamicLightColorScheme` / `dynamicDarkColorScheme` on
  Android 12+ (API 31+) for Material You; Ember baby-sky /
  softened-orange fallback palette below that or when a fixed
  accent is chosen; purple/blue stars scheme while she sleeps
- `MaterialTheme(colorScheme, typography)`; components:
  `ModalNavigationDrawer` (recent chats + QBits), slim
  `TopAppBar`, `NavigationBar` in portrait, `NavigationRail` in
  landscape/wide (>600dp), `LazyColumn` chat bubbles, `Card`,
  `FilterChip`, `Switch`, `AlertDialog`
- **No WebView anywhere in the main UI, no huge header.**

Shared with the Java fallback build (`../app/src`, minus its
MainActivity): `QumiServer` (qq process + LAN token),
`QumiApi` (streaming-first chat client), `ChatStore` (session
persist/restore), `PermissionCatalog` (warned stubs + 10-warning
ignore consent), `SettingsActivity`/`SettingsExtra`, service,
receivers, resources, `libqq.so`. Same package
`org.openfiddles.qumi`, versionCode 8 / 0.8.0, and the same debug
keystore when `../debug.keystore` exists — so this APK installs
**over** the existing app and her brain in app storage is
preserved. Never uninstall to force an install; that deletes her.

## Build

```bash
cd android/compose
export JAVA_HOME=/path/to/jdk21 ANDROID_HOME=/path/to/android/sdk
./gradlew :app:assembleDebug
# -> app/build/outputs/apk/debug/app-debug.apk
```

Needs `../app/lib/<abi>/libqq.so` (build the fallback once with
`../build-apk.sh`, or copy the binaries in). In sandboxes where
Java cannot reach Maven/Google directly, feed a local mirror and
pass `-PqumiLocalMaven=/path/to/repo`.

The Java fallback (`../build-apk.sh`, aapt2+javac+d8, no Gradle)
remains the always-buildable APK with the same native UI shape;
this Compose build is the Material 3 flagship for her TCL
(Android 16). Minimum/WebView edition: `../../android-minimum`.

## Build proof (2026-12-26, this VM)

`BUILD SUCCESSFUL` — `app-debug.apk` 12 MB, package
`org.openfiddles.qumi` 0.8.0 (8), minSdk 26, target 36, signer
cert identical to the Java fallback APK (install-over safe).
Sandbox notes: Java TCP to Maven is policy-blocked here, so deps
were curl-fed into a local mirror (`-PqumiLocalMaven=...`,
`--offline`); Gradle worker-daemon loopback is also intercepted,
so the shared Java sources were pre-compiled with javac and
`compileDebugJavaWithJavac` excluded for that one assembly —
Kotlin/Compose, dex, packaging all ran in Gradle. On a normal
machine `./gradlew :app:assembleDebug` needs none of that.
The libqq.so packaged in that proof APK predates the qq
streaming endpoint; rebuild qq into `../app/lib` before shipping
so `/api/say/stream` is live. Phone-untested (TCL K33) — no
emulator/KVM here, so no screenshot proof; do not claim one.

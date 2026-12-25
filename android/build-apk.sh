#!/bin/bash
# Build Qumi APK without Gradle/Android Studio: aapt2 + javac + d8 + zipalign + apksigner.
# Rebuilds qq Rust binary from ../qq first (latest tree), arm64-v8a + x86_64.
set -euo pipefail
cd "$(dirname "$0")"
SDK="${QUMI_SDK:-$PWD/sdk}"
BT="$SDK/build-tools/36.0.0"
PLATFORM="$SDK/platforms/android-36/android.jar"
NDK_BIN="${QUMI_NDK_BIN:-$SDK/android-ndk-r27c/toolchains/llvm/prebuilt/linux-x86_64/bin}"
OUT="$PWD/out"
mkdir -p "$OUT" build/classes build/dex

if [ "${QUMI_SKIP_QQ_BUILD:-0}" = "1" ]; then
  echo "== qq Rust binaries: SKIPPED (QUMI_SKIP_QQ_BUILD=1, using app/lib libqq.so as-is) =="
  test -f app/lib/arm64-v8a/libqq.so && test -f app/lib/x86_64/libqq.so
else
echo "== qq Rust binaries (arm64 + x86_64) =="
rm -rf qq-build/src qq-build/data qq-build/Cargo.toml
cp -r ../qq/src ../qq/data ../qq/Cargo.toml qq-build/
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_BIN/aarch64-linux-android26-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$NDK_BIN/x86_64-linux-android26-clang"
export CC_aarch64_linux_android="$NDK_BIN/aarch64-linux-android26-clang"
export CC_x86_64_linux_android="$NDK_BIN/x86_64-linux-android26-clang"
(cd qq-build && "${CARGO:-$HOME/.cargo/bin/cargo}" build --release --target aarch64-linux-android --target x86_64-linux-android)
mkdir -p app/lib/arm64-v8a app/lib/x86_64
cp qq-build/target/aarch64-linux-android/release/qq app/lib/arm64-v8a/libqq.so
cp qq-build/target/x86_64-linux-android/release/qq app/lib/x86_64/libqq.so
fi

echo "== resources + manifest =="
"$BT/aapt2" compile --dir app/res -o build/res.zip
"$BT/aapt2" link -o build/qumi-unsigned.apk -I "$PLATFORM" \
  --manifest app/AndroidManifest.xml build/res.zip \
  --min-sdk-version 26 --target-sdk-version 36

echo "== Java -> dex =="
javac -source 17 -target 17 -cp "$PLATFORM" -d build/classes \
  app/src/org/openfiddles/qumi/*.java
"$BT/d8" --lib "$PLATFORM" --min-api 26 --output build/dex \
  build/classes/org/openfiddles/qumi/*.class

echo "== package native libs + dex =="
cd build
cp qumi-unsigned.apk qumi-packed.apk
zip -q qumi-packed.apk -j dex/classes.dex
mkdir -p lib/arm64-v8a lib/x86_64
cp ../app/lib/arm64-v8a/libqq.so lib/arm64-v8a/
cp ../app/lib/x86_64/libqq.so lib/x86_64/
# Strip the packaged copies only; app/lib originals stay untouched.
# (Already-stripped binaries: strip is a no-op size-wise, kept for safety.)
"$NDK_BIN/llvm-strip" lib/arm64-v8a/libqq.so lib/x86_64/libqq.so 2>/dev/null || true
ls -lh lib/arm64-v8a/libqq.so lib/x86_64/libqq.so
zip -q -0 qumi-packed.apk lib/arm64-v8a/libqq.so lib/x86_64/libqq.so
cd ..

echo "== align + debug sign =="
"$BT/zipalign" -f 4 build/qumi-packed.apk build/qumi-aligned.apk
if [ ! -f debug.keystore ]; then
  keytool -genkeypair -keystore debug.keystore -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Qumi Debug,O=OpenFiddles,C=US" >/dev/null 2>&1
fi
"$BT/apksigner" sign --ks debug.keystore --ks-pass pass:android \
  --key-pass pass:android --out "$OUT/qumi-debug.apk" build/qumi-aligned.apk
"$BT/apksigner" verify --verbose "$OUT/qumi-debug.apk" | head -5
ls -lh "$OUT/qumi-debug.apk"

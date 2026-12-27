#!/bin/bash
# Build Qumi Minimum APK without Gradle: aapt2 + javac + d8 +
# zipalign + apksigner. Reuses libqq.so from ../android/app/lib
# (build the main app first, or set QUMI_LIBQQ_DIR).
set -euo pipefail
cd "$(dirname "$0")"
SDK="${QUMI_SDK:-$PWD/../android/sdk}"
BT="$SDK/build-tools/36.0.0"
PLATFORM="$SDK/platforms/android-36/android.jar"
OUT="$PWD/out"
mkdir -p "$OUT" build/classes build/dex app/lib/arm64-v8a app/lib/x86_64

LIBQQ_DIR="${QUMI_LIBQQ_DIR:-$PWD/../android/app/lib}"
for abi in arm64-v8a x86_64; do
  if [ ! -f "app/lib/$abi/libqq.so" ]; then
    cp "$LIBQQ_DIR/$abi/libqq.so" "app/lib/$abi/libqq.so"
  fi
done

echo "== resources + manifest =="
"$BT/aapt2" compile --dir app/res -o build/res.zip
"$BT/aapt2" link -o build/qumi-minimum-unsigned.apk -I "$PLATFORM" \
  --manifest app/AndroidManifest.xml build/res.zip \
  --min-sdk-version 26 --target-sdk-version 36

echo "== Java -> dex =="
javac -source 17 -target 17 -cp "$PLATFORM" -d build/classes \
  app/src/org/openfiddles/qumi/minimum/*.java
"$BT/d8" --lib "$PLATFORM" --min-api 26 --output build/dex \
  build/classes/org/openfiddles/qumi/minimum/*.class

echo "== package =="
cd build
cp qumi-minimum-unsigned.apk qumi-minimum-packed.apk
zip -q qumi-minimum-packed.apk -j dex/classes.dex
mkdir -p lib/arm64-v8a lib/x86_64
cp ../app/lib/arm64-v8a/libqq.so lib/arm64-v8a/
cp ../app/lib/x86_64/libqq.so lib/x86_64/
zip -q -0 qumi-minimum-packed.apk lib/arm64-v8a/libqq.so lib/x86_64/libqq.so
cd ..

echo "== align + debug sign =="
"$BT/zipalign" -f 4 build/qumi-minimum-packed.apk build/qumi-minimum-aligned.apk
# Reuse the main app debug keystore when present (same signer).
KS="${QUMI_DEBUG_KEYSTORE:-$PWD/../android/debug.keystore}"
if [ ! -f "$KS" ]; then
  KS="$PWD/debug.keystore"
  if [ ! -f "$KS" ]; then
    keytool -genkeypair -keystore "$KS" -storepass android -keypass android \
      -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
      -dname "CN=Qumi Debug,O=OpenFiddles,C=US" >/dev/null 2>&1
  fi
fi
"$BT/apksigner" sign --ks "$KS" --ks-pass pass:android \
  --key-pass pass:android --out "$OUT/qumi-minimum-debug.apk" \
  build/qumi-minimum-aligned.apk
"$BT/apksigner" verify --verbose "$OUT/qumi-minimum-debug.apk" | head -5
ls -lh "$OUT/qumi-minimum-debug.apk"

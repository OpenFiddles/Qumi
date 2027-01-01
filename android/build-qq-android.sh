#!/bin/bash
# Cross-compile qq (Rust) for Android: arm64-v8a (her TCL) and x86_64
# (emulator). Copies the two binaries into app/lib/<abi>/libqq.so so the
# Compose and Java builds package the same brain.
set -euo pipefail
cd "$(dirname "$0")"
SDK="${QUMI_SDK:-$PWD/sdk}"
NDK_BIN="${QUMI_NDK_BIN:-$SDK/android-ndk-r27c/toolchains/llvm/prebuilt/linux-x86_64/bin}"

rm -rf qq-build/src qq-build/data qq-build/Cargo.toml qq-build/Cargo.lock
mkdir -p qq-build
cp -r ../qq/src ../qq/data ../qq/Cargo.toml ../qq/Cargo.lock qq-build/
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK_BIN/aarch64-linux-android26-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$NDK_BIN/x86_64-linux-android26-clang"
export CC_aarch64_linux_android="$NDK_BIN/aarch64-linux-android26-clang"
export CC_x86_64_linux_android="$NDK_BIN/x86_64-linux-android26-clang"
# TLS deps (ring) build C code and ask cc-rs for the target ar; the
# NDK ships llvm-ar, not a target-prefixed aarch64-linux-android-ar.
export AR_aarch64_linux_android="$NDK_BIN/llvm-ar"
export AR_x86_64_linux_android="$NDK_BIN/llvm-ar"
(cd qq-build && "${CARGO:-$HOME/.cargo/bin/cargo}" build --release --features tls --target aarch64-linux-android --target x86_64-linux-android)
mkdir -p app/lib/arm64-v8a app/lib/x86_64
cp qq-build/target/aarch64-linux-android/release/qq app/lib/arm64-v8a/libqq.so
cp qq-build/target/x86_64-linux-android/release/qq app/lib/x86_64/libqq.so
ls -lh app/lib/arm64-v8a/libqq.so app/lib/x86_64/libqq.so

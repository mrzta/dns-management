#!/bin/bash
# Builds the Rust core for the app. Run it before Gradle, and again after changing core/.
# Needs cargo-ndk and ANDROID_NDK_HOME. Pass "x86_64" to build only for the emulator.
set -euo pipefail
cd "$(dirname "$0")/../core"
targets=("${@:-arm64-v8a}")
[ $# -gt 0 ] || targets+=(x86_64)
# Phones with 16 KB memory pages need this alignment.
export RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384" CARGO_TARGET_DIR=target/android
cargo ndk --platform 26 "${targets[@]/#/--target=}" -o ../android/app/src/main/jniLibs build --release --locked --lib

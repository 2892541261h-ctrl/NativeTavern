#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"
cargo build --locked --lib
case "$(uname)" in
    Darwin) lib=target/debug/libnative_tavern.dylib ;;
    Linux) lib=target/debug/libnative_tavern.so ;;
    *) echo "请使用 Linux 或 macOS 构建绑定"; exit 1 ;;
esac
cargo run --locked --features bindings --bin bindgen -- generate --library "$lib" --language kotlin --out-dir android/app/src/main/java --no-format
cargo run --locked --features bindings --bin bindgen -- generate --library "$lib" --language swift --out-dir bindings/swift --no-format
if [[ "${1:-}" == bindings ]]; then exit 0; fi
: "${ANDROID_NDK_HOME:?请设置 ANDROID_NDK_HOME}"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo ndk -p 28 -t arm64-v8a -t x86_64 -t armeabi-v7a -o android/app/src/main/jniLibs build --locked --release --lib

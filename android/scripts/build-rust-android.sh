#!/usr/bin/env bash
# Cross-compile openconverter-uniffi for Android ABIs (arm64-v8a, x86_64) and
# regenerate Kotlin UniFFI bindings using the workspace-pinned uniffi-bindgen.
#
# Prerequisites (run in CI or developer shell with Android NDK installed):
#   rustup target add aarch64-linux-android x86_64-linux-android
#   cargo install cargo-ndk --locked
#   export ANDROID_NDK_HOME=/path/to/android-ndk   # or ANDROID_NDK_ROOT
#
# Note: openconverter-core is built with --no-default-features, so no OpenSSL
# or C sqlite3 is required on Android.
set -euo pipefail

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ANDROID_DIR=$(cd -- "$SCRIPT_DIR/.." && pwd)
REPO_ROOT=$(cd -- "$ANDROID_DIR/.." && pwd)
CRATE_DIR="$REPO_ROOT/crates/openconverter-uniffi"
JNILIBS_DIR="$ANDROID_DIR/app/src/main/jniLibs"
KOTLIN_OUT_DIR="$ANDROID_DIR/app/src/main/kotlin"

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "cargo-ndk is required (install via: cargo install cargo-ndk --locked)" >&2
  exit 1
fi

if [[ -z "${ANDROID_NDK_HOME:-}" && -z "${ANDROID_NDK_ROOT:-}" ]]; then
  echo "Set ANDROID_NDK_HOME (or ANDROID_NDK_ROOT) before running this script." >&2
  exit 1
fi

mkdir -p "$JNILIBS_DIR" "$KOTLIN_OUT_DIR"

echo "Building Android shared libraries (arm64-v8a, x86_64)..."
cargo ndk \
  --manifest-path "$CRATE_DIR/Cargo.toml" \
  -t arm64-v8a \
  -t x86_64 \
  -o "$JNILIBS_DIR" \
  build --release --locked

echo "Generating Kotlin UniFFI bindings from arm64-v8a library..."
cargo run \
  --manifest-path "$CRATE_DIR/Cargo.toml" \
  --features bindgen \
  --bin uniffi-bindgen \
  -- generate \
  --library "$JNILIBS_DIR/arm64-v8a/libopenconverter_uniffi.so" \
  --language kotlin \
  --out-dir "$KOTLIN_OUT_DIR"

echo "Done:"
ls -lh "$JNILIBS_DIR"/arm64-v8a/libopenconverter_uniffi.so "$JNILIBS_DIR"/x86_64/libopenconverter_uniffi.so

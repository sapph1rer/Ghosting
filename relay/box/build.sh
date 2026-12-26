#!/usr/bin/env bash
# Builds relay/src/dash/box.wasm. Needs: rustup target add wasm32-unknown-unknown
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_TARGET_DIR=../../target/wasm
home=$(cygpath -m ~ 2>/dev/null || echo ~)
here=$(cygpath -m "$PWD/../.." 2>/dev/null || (cd ../.. && pwd))
RUSTFLAGS="--cfg getrandom_backend=\"custom\" --remap-path-prefix=$home=~ --remap-path-prefix=$here=." \
    cargo build --release --locked --target wasm32-unknown-unknown
cp ../../target/wasm/wasm32-unknown-unknown/release/box.wasm ../src/dash/box.wasm

#!/usr/bin/env bash
# Builds the relay for a Linux server, inside WSL (Ubuntu 24.04). The result is target/linux/relay.
set -euo pipefail
cd "$(dirname "$0")/.."
if ! command -v cc >/dev/null; then
    apt-get -qq update
    DEBIAN_FRONTEND=noninteractive apt-get -qq -y install build-essential cmake curl ca-certificates >/dev/null
fi
[ -x ~/.cargo/bin/cargo ] || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
# Kept on the Linux disk: far faster there than on drive C.
CARGO_TARGET_DIR=~/ghosting-target ~/.cargo/bin/cargo build --release --locked -p relay
mkdir -p target/linux
cp ~/ghosting-target/release/relay target/linux/relay

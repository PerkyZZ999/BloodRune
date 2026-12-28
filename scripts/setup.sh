#!/usr/bin/env bash
# Prepares a checkout: the pinned Blood compiler in .work/, and the Rust bridge in sdk/vendor/lib/.
# Needs curl, tar, Clang 16+, Cargo with Rust 1.99+, and network access on the first run.
set -euo pipefail
cd "$(dirname "$0")/.."

BLOOD_VERSION=0.0.25
BLOOD_SHA256=0c5e90877eda2a174500dbe02f37b35b0c5e771a7e60919b3eb42cb517fd7e84
JOBS=${JOBS:-4}

toolchain=.work/toolchain/blood-$BLOOD_VERSION
if [ ! -x "$toolchain/blood" ]; then
    archive=blood-$BLOOD_VERSION-linux-x86_64.tar.gz
    mkdir -p "$toolchain"
    curl -fsSL --retry 3 -o ".work/toolchain/$archive" \
        "https://github.com/anomalyco/blood/releases/download/v$BLOOD_VERSION/$archive"
    echo "$BLOOD_SHA256  .work/toolchain/$archive" | sha256sum -c -
    tar -xzf ".work/toolchain/$archive" -C "$toolchain"
    [ -x "$toolchain/blood" ] || { echo "setup: $toolchain/blood is missing after unpacking" >&2; exit 1; }
fi

export CARGO_TARGET_DIR=$PWD/.work/target
cargo build --locked --release -j "$JOBS" --manifest-path bridge/Cargo.toml
# Blood refuses symlinks here. Replacing by rename never leaves a half-written archive.
mkdir -p sdk/vendor/lib
cp .work/target/release/libbloodrune_bridge.a sdk/vendor/lib/libbloodrune_bridge.a.new
mv -f sdk/vendor/lib/libbloodrune_bridge.a.new sdk/vendor/lib/libbloodrune_bridge.a

echo "setup: ready. Try: $toolchain/blood run window.main"

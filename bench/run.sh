#!/usr/bin/env bash
# Measures examples/archive against the same program written in Rust (bench/native), in a private
# virtual KWin session. Both use the same Rune build with its frame clock turned on. Writes
# .work/bench/report.md and prints it. The first run compiles Rune again with that clock.
# Usage: bench/run.sh [RUNS]   (after scripts/setup.sh; needs the tools of tests/interop/run.sh)
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
work=$root/.work/bench

if [ "${1:-}" = --inside ]; then
    unset DISPLAY WAYLAND_DISPLAY
    KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 kwin_wayland --virtual --width 1000 --height 700 \
        --socket bloodrune-test --no-lockscreen >"$work/kwin.log" 2>&1 </dev/null &
    kwin=$!
    trap 'kill $kwin 2>/dev/null; wait $kwin 2>/dev/null || true' EXIT
    for _ in $(seq 100); do [ -S "$XDG_RUNTIME_DIR/bloodrune-test" ] && break; sleep 0.1; done
    WAYLAND_DISPLAY=bloodrune-test /usr/bin/python3 bench/measure.py "$work" "$2"
    exit
fi

mkdir -p "$work/sdk/vendor/lib"
export CARGO_TARGET_DIR=$root/.work/target-profile
jobs=${JOBS:-4}
cargo build --locked --release -j "$jobs" --features frame-profile --manifest-path bridge/Cargo.toml
cargo build --locked --release -j "$jobs" --manifest-path bench/native/Cargo.toml
cp "$CARGO_TARGET_DIR/release/native-archive" "$work/rune"

# A second workspace, because Blood links the archive inside the package.
cp sdk/*.blood "$work/sdk/"
mkdir -p "$work/examples/archive"
cp examples/archive/*.blood "$work/examples/archive/"
echo 'Workspace { members: ["sdk", "examples/archive"], toolchain: "0.0.25" }' >"$work/workspace.blood"
cp "$CARGO_TARGET_DIR/release/libbloodrune_bridge.a" "$work/sdk/vendor/lib/"
(cd "$work" && "$root/.work/toolchain/blood-0.0.25/blood" build archive.main -o "$work/bloodrune")

XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR
trap 'rm -rf "$XDG_RUNTIME_DIR"' EXIT
dbus-run-session --config-file=tests/interop/bus.conf -- "$0" --inside "${1:-5}" 2>"$work/session.log"

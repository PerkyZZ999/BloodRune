#!/usr/bin/env bash
# Window lifetime tests against real Wayland windows, inside a private virtual KWin session, so
# nothing appears on or depends on the desktop. Needs kwin_wayland, dbus-run-session, busctl,
# spectacle, ImageMagick, libei and /usr/bin/python3 with PyGObject.
# Usage: tests/interop/run.sh   (after scripts/setup.sh)
set -uo pipefail
cd "$(dirname "$0")/../.."

if [ "${1:-}" != --inside ]; then
    blood=$PWD/.work/toolchain/blood-0.0.25/blood
    mkdir -p .work/interop
    "$blood" build interop.main -o .work/interop/interop || exit 1
    "$blood" build counter.main -o .work/interop/counter || exit 1
    "$blood" build archive.main -o .work/interop/archive || exit 1
    export CARGO_TARGET_DIR=$PWD/.work/target
    cargo test --locked --release --lib --no-run --manifest-path bridge/Cargo.toml || exit 1
    # Set before the private bus starts, so nothing in it touches the real session.
    XDG_RUNTIME_DIR=$(mktemp -d)
    export XDG_RUNTIME_DIR
    trap 'rm -rf "$XDG_RUNTIME_DIR"' EXIT
    timeout -k 5 120 dbus-run-session --config-file=tests/interop/bus.conf -- "$0" --inside 2>.work/interop/session.log
    exit
fi

out=$PWD/.work/interop
bin=$out/interop
unset DISPLAY WAYLAND_DISPLAY
KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 kwin_wayland --virtual --width 1000 --height 700 --socket bloodrune-test --no-lockscreen \
    >"$out/kwin.log" 2>&1 </dev/null &
kwin=$!
trap 'kill $kwin 2>/dev/null; wait $kwin 2>/dev/null' EXIT
for _ in $(seq 100); do [ -S "$XDG_RUNTIME_DIR/bloodrune-test" ] && break; sleep 0.1; done
[ -S "$XDG_RUNTIME_DIR/bloodrune-test" ] || { echo "FAIL: virtual compositor did not start"; exit 1; }

failures=0
fail() { echo "FAIL $1: $2 (log: .work/interop/$1.log)"; failures=$((failures + 1)); }

# scenario NAME STATUS [LOG]: runs it with a protocol trace and checks the exit status.
scenario() {
    local log=${3:-$1}
    WAYLAND_DISPLAY=${display-bloodrune-test} WAYLAND_DEBUG=1 \
        timeout -k 2 20 "$bin" "$1" >"$out/$log.log" 2>&1 </dev/null
    local status=$?
    if [ $status = "$2" ]; then echo "ok   $log exits $status"; else fail "$log" "exit $status, want $2"; fi
}
has() { if grep -qF -- "$2" "$out/$1.log"; then echo "ok   $1 has '$2'"; else fail "$1" "no '$2'"; fi; }
lacks() { if grep -qF -- "$2" "$out/$1.log"; then fail "$1" "unexpected '$2'"; else echo "ok   $1 lacks '$2'"; fi; }

# The positive control for the trace: a normal window does announce its title. (R-001, R-009)
scenario close-by-app 7
has close-by-app 'set_title("BloodRune interop")'
has close-by-app 'interop: cleaned up'

# (R-002)
scenario wrong-abi 7
lacks wrong-abi 'wl_'

scenario close-at-once 7
has close-at-once 'interop: cleaned up'

# No display server at all: an error message, not a hang or a crash.
display= scenario close-by-user 1 no-display
has no-display 'interop: event loop: '

# (R-010)
scenario trap-in-view 101
has trap-in-view 'main.blood'

# Closes the window titled $1, as its title bar button would.
close_window() {
    cat >"$XDG_RUNTIME_DIR/close-$2.js" <<E2
for (const w of workspace.windowList()) if (w.caption.indexOf("$1") >= 0) w.closeWindow();
E2
    busctl --user call org.kde.KWin /Scripting org.kde.kwin.Scripting loadScript s "$XDG_RUNTIME_DIR/close-$2.js"
    busctl --user call org.kde.KWin /Scripting org.kde.kwin.Scripting start
}
shot() {
    WAYLAND_DISPLAY=bloodrune-test QT_QPA_PLATFORM=wayland timeout 8 spectacle -b -n -f -o "$out/$1.png"
}

# The compositor closes the window. (R-009)
rm -f "$out"/*.png
(
    sleep 2
    shot label
    close_window "BloodRune interop" interop
) >"$out/close-script.log" 2>&1 &
scenario close-by-user 7
has close-by-user 'interop: cleaned up'

# The label is really drawn: light pixels in the middle of the centered dark window. Rune once
# opened blank windows here because static linking dropped its startup constructor. (R-001)
peak=$(magick "$out/label.png" -gravity center -crop 200x80+0+10 -colorspace gray \
    -format '%[fx:int(100*maxima)]' info: 2>/dev/null)
if [ "${peak:-0}" -ge 60 ]; then echo "ok   label is drawn"; else fail close-by-user "no label, peak brightness ${peak:-unknown}%"; fi

# drive PROGRAM NAME WANT ACTION...: sends input to an example, closes its window and looks for WANT
# in its output.
drive() {
    local program=$1 name=$2 want=$3
    shift 3
    (
        sleep 1.5
        WAYLAND_DISPLAY=bloodrune-test /usr/bin/python3 tests/interop/input.py "$@" sleep:0.3
        shot "$name"
        close_window "BloodRune $program" "$name"
    ) >"$out/$name-input.log" 2>&1 &
    bin=$out/$program scenario "" 0 "$name"
    has "$name" "$want"
    wait $!
}
counter() { drive counter "$1" "counter: closed at $2" "${@:3}"; }

# The window is centered, so "Add one" and "Reset" are where the click coordinates say.
add=462,378 reset=548,378 tab=15 enter=28 space=57
counter untouched 0
counter one-click 1 click:$add
# One click and one keyboard activation, from zero to two. (R-003)
counter click-and-key 2 click:$add key:$enter
counter keyboard-only 2 key:$tab key:$enter key:$space
counter quick-clicks 5 click:$add click:$add click:$add click:$add click:$add
counter reset 1 click:$add click:$add click:$reset click:$add

# A search, a wheel turn, a chosen row, and an import that is cancelled while it runs. (R-006, R-007)
# The "m" key is 50, "a" 30, "p" 25.
drive archive archive-browse "archive: closed, Import.Idle, search 'map', Selected map-" \
    click:500,75 key:50 key:30 key:25 sleep:0.2 wheel:500,400,20 sleep:0.5 click:500,400
drive archive archive-cancel "archive: closed, Import.Cancelled" click:607,115 sleep:0.6 click:607,115
drive archive archive-close "archive: closed, Import.Running" click:607,115 sleep:0.6

# 100 windows closed with a press still waiting. (R-004)
WAYLAND_DISPLAY=bloodrune-test timeout -k 2 60 cargo test --locked --release --lib \
    --manifest-path bridge/Cargo.toml -- --ignored --nocapture >"$out/cycles.log" 2>&1
if grep -q "1 passed" "$out/cycles.log"; then echo "ok   100 cycles closed during input"; else fail cycles "see log"; fi

[ $failures = 0 ] && echo "interop: all passed" || { echo "interop: $failures failed"; exit 1; }

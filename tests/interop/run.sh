#!/usr/bin/env bash
# Window lifetime tests against real Wayland windows, inside a private virtual KWin session, so
# nothing appears on or depends on the desktop. Needs kwin_wayland, dbus-run-session, busctl,
# spectacle and ImageMagick.
# Usage: tests/interop/run.sh   (after scripts/setup.sh)
set -uo pipefail
cd "$(dirname "$0")/../.."

if [ "${1:-}" != --inside ]; then
    blood=$PWD/.work/toolchain/blood-0.0.25/blood
    mkdir -p .work/interop
    "$blood" build interop.main -o .work/interop/interop || exit 1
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
KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 kwin_wayland --virtual --width 1000 --height 700 --socket bloodrune-test --no-lockscreen \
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

# The compositor closes the window, as its title bar button would. (R-009)
cat >"$XDG_RUNTIME_DIR/close.js" <<'E2'
for (const w of workspace.windowList()) if (w.caption.indexOf("BloodRune interop") >= 0) w.closeWindow();
E2
rm -f "$out/label.png"
(
    sleep 3
    WAYLAND_DISPLAY=bloodrune-test QT_QPA_PLATFORM=wayland timeout 8 \
        spectacle -b -n -f -o "$out/label.png"
    busctl --user call org.kde.KWin /Scripting org.kde.kwin.Scripting loadScript s "$XDG_RUNTIME_DIR/close.js"
    busctl --user call org.kde.KWin /Scripting org.kde.kwin.Scripting start
) >"$out/close-script.log" 2>&1 &
scenario close-by-user 7
has close-by-user 'interop: cleaned up'

# The label is really drawn: light pixels in the middle of the centered dark window. Rune once
# opened blank windows here because static linking dropped its startup constructor. (R-001)
peak=$(magick "$out/label.png" -gravity center -crop 200x80+0+10 -colorspace gray \
    -format '%[fx:int(100*maxima)]' info: 2>/dev/null)
if [ "${peak:-0}" -ge 60 ]; then echo "ok   label is drawn"; else fail close-by-user "no label, peak brightness ${peak:-unknown}%"; fi

[ $failures = 0 ] && echo "interop: all passed" || { echo "interop: $failures failed"; exit 1; }

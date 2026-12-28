#!/usr/bin/env bash
# Builds and tests both examples as an outside project would, in a new workspace set up as README.md
# describes, and checks that they need nothing private. (R-008)
# Usage: tests/consumer.sh   (after scripts/setup.sh)
set -euo pipefail
cd "$(dirname "$0")/.."
blood=$PWD/.work/toolchain/blood-0.0.25/blood

# No foreign code, and no direct bridge call. `needs { bloodrune.Bridge }` and `provide` are public.
if grep -nE '\bextern\b|\bBridge\.[a-z]' examples/*/*.blood; then
    echo "consumer: an example reaches into the bridge" >&2
    exit 1
fi

project=$(mktemp -d)
trap 'rm -rf "$project"' EXIT
mkdir "$project/bloodrune"
git ls-files -z -- sdk | xargs -0 cp --parents -t "$project/bloodrune"
mkdir -p "$project/bloodrune/sdk/vendor/lib"
cp sdk/vendor/lib/libbloodrune_bridge.a "$project/bloodrune/sdk/vendor/lib/"
for app in counter archive; do
    cp -r "examples/$app" "$project/$app"
    sed -i 's#"../../sdk"#"../bloodrune/sdk"#' "$project/$app/package.blood"
done
echo 'Workspace { members: ["counter", "archive", "bloodrune/sdk"], toolchain: "0.0.25" }' >"$project/workspace.blood"

cd "$project"
"$blood" check
"$blood" test
for app in counter archive; do "$blood" build "$app.main" -o "$project/$app-bin"; done
# The programs carry the bridge with them.
if ldd "$project/counter-bin" | grep -i bloodrune; then exit 1; fi
echo "consumer: passed"

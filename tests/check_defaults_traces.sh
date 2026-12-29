#!/usr/bin/env bash
# Exercise discovery with the just-built helper, independent of installed binaries.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked -j 2 --bin plugin-defaults
fixture="$(mktemp -d)"
trap 'rm -rf "$fixture"' EXIT
mkdir -p "$fixture"/{home,dist}
cp -R install.sh configs assets installer lib default.json .installer-support "$fixture/"
cp "${CARGO_TARGET_DIR:-target}/debug/plugin-defaults" "$fixture/dist/"
cd "$fixture"
export HOME="$fixture/home"
unset MT_STACK_VERBOSE
bash install.sh --list-components >quiet 2>quiet.err || { tail -c 400 quiet.err >&2; exit 1; }
grep -Fxq $'plugin-commit-guidelines\tCommit Guidelines\toff\tPlugins' quiet
wc -c quiet.err
test ! -s quiet.err
MT_STACK_VERBOSE=1 bash install.sh --list-components >verbose 2>verbose.err
cmp quiet verbose
grep -q DefaultsArgs verbose.err
printf '{' >default.json
if bash install.sh --list-components >failed 2>failed.err; then
    exit 1
fi
grep -q 'EOF while parsing' failed.err

#!/usr/bin/env bash
# Exercise main-branch revision detection and isolated binary publishing with
# a fake Cargo command, without touching the user's Codex source or homes.
set -euo pipefail

test_root="$(mktemp -d)"
trap 'rm -rf "$test_root"' EXIT
export TARGET_HOME="$test_root/home"
export CODEX_FORK_DIR="$test_root/codex"
export CODEX_NPM_PREFIX="$test_root/main-prefix"
export RUSTY_V8_ARCHIVE="$test_root/v8.a.gz"
export RUSTY_V8_SRC_BINDING_PATH="$test_root/v8.rs"
touch "$RUSTY_V8_ARCHIVE" "$RUSTY_V8_SRC_BINDING_PATH"
mkdir -p "$TARGET_HOME/.cargo/bin" "$CODEX_FORK_DIR/codex-rs"
git -C "$CODEX_FORK_DIR" init -q -b main
git -C "$CODEX_FORK_DIR" config user.name test
git -C "$CODEX_FORK_DIR" config user.email test@example.invalid
printf '[workspace]\nmembers = []\n' >"$CODEX_FORK_DIR/codex-rs/Cargo.toml"
git -C "$CODEX_FORK_DIR" add codex-rs/Cargo.toml
git -C "$CODEX_FORK_DIR" commit -qm initial

cat >"$TARGET_HOME/.cargo/bin/cargo" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$STABLE_GIT_COMMIT" >>"$TARGET_HOME/builds"
mkdir -p "$CARGO_TARGET_DIR/release"
cat >"$CARGO_TARGET_DIR/release/codex" <<EOF
#!/usr/bin/env bash
printf '%s\n' '$STABLE_GIT_COMMIT'
EOF
chmod +x "$CARGO_TARGET_DIR/release/codex"
cat >"$CARGO_TARGET_DIR/release/codex-code-mode-host" <<EOF
#!/usr/bin/env bash
printf '%s\n' '$STABLE_GIT_COMMIT'
EOF
chmod +x "$CARGO_TARGET_DIR/release/codex-code-mode-host"
STUB
chmod +x "$TARGET_HOME/.cargo/bin/cargo"
run_as_target() { "$@"; }
apt_install() { :; }
msg() { printf '%s\n' "$*" >&2; }
log() { printf '%s\n' "$*" >&2; }
source "$(dirname "$0")/../assets/codex_fork_install.sh"

first_revision="$(git -C "$CODEX_FORK_DIR" rev-parse HEAD)"
codex_fork_install_to_prefix "$test_root/qwen" >/dev/null
codex_fork_install_to_prefix "$test_root/openrouter" >/dev/null
[ "$(wc -l <"$TARGET_HOME/builds")" -eq 1 ]
[ "$(cat "$CODEX_NPM_PREFIX/codex-fork-revision")" = "$first_revision" ]
[ "$("$test_root/openrouter/bin/codex")" = "$first_revision" ]
[ "$("$test_root/openrouter/bin/codex-code-mode-host")" = "$first_revision" ]

printf '# changed\n' >>"$CODEX_FORK_DIR/codex-rs/Cargo.toml"
git -C "$CODEX_FORK_DIR" add codex-rs/Cargo.toml
git -C "$CODEX_FORK_DIR" commit -qm changed
second_revision="$(git -C "$CODEX_FORK_DIR" rev-parse HEAD)"
codex_fork_install_to_prefix "$test_root/qwen" >/dev/null
[ "$(wc -l <"$TARGET_HOME/builds")" -eq 2 ]
[ "$(cat "$test_root/qwen/codex-fork-revision")" = "$second_revision" ]
[ "$("$test_root/qwen/bin/codex")" = "$second_revision" ]
[ "$("$test_root/qwen/bin/codex-code-mode-host")" = "$second_revision" ]

printf '# dirty\n' >>"$CODEX_FORK_DIR/codex-rs/Cargo.toml"
codex_fork_install_to_prefix "$test_root/qwen" >/dev/null
[ "$(wc -l <"$TARGET_HOME/builds")" -eq 2 ]

git -C "$CODEX_FORK_DIR" switch -q -c feature
printf '# feature work\n' >>"$CODEX_FORK_DIR/codex-rs/Cargo.toml"
codex_fork_install_to_prefix "$test_root/qwen" >/dev/null
[ "$(wc -l <"$TARGET_HOME/builds")" -eq 2 ]
[ "$(cat "$CODEX_NPM_PREFIX/codex-fork-revision")" = "$second_revision" ]

git -C "$CODEX_FORK_DIR" add codex-rs/Cargo.toml
git -C "$CODEX_FORK_DIR" commit -qm feature-change
third_revision="$(git -C "$CODEX_FORK_DIR" rev-parse HEAD)"
git -C "$CODEX_FORK_DIR" branch -f main "$third_revision"
printf '# still dirty\n' >>"$CODEX_FORK_DIR/codex-rs/Cargo.toml"
codex_fork_install_to_prefix "$test_root/qwen" >/dev/null
[ "$(wc -l <"$TARGET_HOME/builds")" -eq 3 ]
[ "$(cat "$CODEX_NPM_PREFIX/codex-fork-revision")" = "$third_revision" ]
[ "$("$test_root/qwen/bin/codex")" = "$third_revision" ]

rm "$test_root/qwen/bin/codex-code-mode-host"
codex_fork_install_to_prefix "$test_root/qwen" >/dev/null
[ "$(wc -l <"$TARGET_HOME/builds")" -eq 3 ]
[ "$("$test_root/qwen/bin/codex-code-mode-host")" = "$third_revision" ]

printf '#!/usr/bin/env bash\nexit 0\n' >"$test_root/old-npm-codex"
chmod +x "$test_root/old-npm-codex"
ln -sf "$test_root/old-npm-codex" "$test_root/qwen/bin/codex"
codex_fork_install_to_prefix "$test_root/qwen" >/dev/null
[ "$(wc -l <"$TARGET_HOME/builds")" -eq 3 ]
[ ! -L "$test_root/qwen/bin/codex" ]
[ "$("$test_root/qwen/bin/codex")" = "$third_revision" ]

rm "$CODEX_NPM_PREFIX/bin/codex-code-mode-host"
codex_fork_install_to_prefix "$test_root/qwen" >/dev/null
[ "$(wc -l <"$TARGET_HOME/builds")" -eq 4 ]
[ "$("$CODEX_NPM_PREFIX/bin/codex-code-mode-host")" = "$third_revision" ]

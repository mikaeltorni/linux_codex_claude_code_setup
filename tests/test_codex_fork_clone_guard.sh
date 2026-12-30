#!/usr/bin/env bash
# Exercise the hardened Codex fork clone path in assets/codex_fork_install.sh:
# non-allowlisted CODEX_FORK_REPOSITORY_URL fails closed before any git command,
# an allowlisted URL is cloned --single-branch and the cloned commit is recorded
# and verified via rev-parse. No real network or user checkout is touched.
set -euo pipefail

test_root="$(mktemp -d)"
trap 'rm -rf "$test_root"' EXIT
export TARGET_HOME="$test_root/home"
export CODEX_FORK_DIR="$test_root/codex"
export GIT_CALLS="$test_root/git-calls"
mkdir -p "$TARGET_HOME"

# run_as_target emulates git just enough for the clone path and records calls.
run_as_target() {
  printf '%s\n' "$*" >>"$GIT_CALLS"
  case "$*" in
    "git check-ref-format "*)
      return 0
      ;;
    "git clone "*)
      # args: git clone --branch <sel> --single-branch <url> <dir>
      local dir="${*: -1}"
      mkdir -p "$dir/.git" "$dir/codex-rs"
      printf '[workspace]\nmembers = []\n' >"$dir/codex-rs/Cargo.toml"
      return 0
      ;;
    "git -C "*" rev-parse HEAD"*)
      printf 'cafe1234\n'
      ;;
    "git -C "*" rev-parse --verify HEAD"*|"git -C "*" rev-parse --verify refs/heads/main"*)
      printf 'cafe1234\n'
      ;;
    "git -C "*" symbolic-ref "*)
      printf 'main\n'
      ;;
    "git -C "*" diff "*)
      return 0
      ;;
    "mkdir -p "*)
      "$@"
      ;;
    *)
      return 0
      ;;
  esac
}
msg() { printf '%s\n' "$*" >&2; }
log() { printf '%s\n' "$*" >&2; }
# shellcheck source=/dev/null
source "$(dirname "$0")/../assets/codex_fork_install.sh"

# 1. Non-allowlisted URL: refused before any git clone runs.
rm -rf "$CODEX_FORK_DIR" "$GIT_CALLS"
CODEX_FORK_REPOSITORY_URL="https://evil.example/codex.git" codex_fork_main_revision >/dev/null 2>"$test_root/err" && {
  echo "FAIL: non-allowlisted URL was accepted" >&2
  exit 1
}
grep -q "not allowlisted" "$test_root/err"
if [ -f "$GIT_CALLS" ] && grep -q "clone" "$GIT_CALLS"; then
  echo "FAIL: git clone ran for a non-allowlisted URL" >&2
  exit 1
fi
[ ! -e "$CODEX_FORK_DIR" ]

# 2. ssh/git@/local forms are rejected too.
for bad in "git@github.com:mikaeltorni/codex.git" "ssh://git@github.com/mikaeltorni/codex.git" "/local/codex.git" "https://github.com/other-owner/codex.git"; do
  rm -rf "$CODEX_FORK_DIR" "$GIT_CALLS"
  if CODEX_FORK_REPOSITORY_URL="$bad" codex_fork_main_revision >/dev/null 2>&1; then
    echo "FAIL: accepted $bad" >&2
    exit 1
  fi
  if [ -f "$GIT_CALLS" ] && grep -q "clone" "$GIT_CALLS"; then
    echo "FAIL: git clone ran for $bad" >&2
    exit 1
  fi
done

# 3. Allowlisted URL: clone is --single-branch and the cloned commit is verified.
rm -rf "$CODEX_FORK_DIR" "$GIT_CALLS"
CODEX_FORK_REPOSITORY_URL="https://github.com/mikaeltorni/codex.git" codex_fork_main_revision >"$test_root/rev" 2>"$test_root/out"
[ "$(cat "$test_root/rev")" = "cafe1234" ]
grep -q -- "--single-branch" "$GIT_CALLS"
grep -q "clone --branch main --single-branch https://github.com/mikaeltorni/codex.git $CODEX_FORK_DIR" "$GIT_CALLS"
grep -q "rev-parse HEAD" "$GIT_CALLS"
grep -q "rev-parse --verify HEAD" "$GIT_CALLS"
grep -q "Cloned the Codex fork at commit: cafe1234" "$test_root/out"

# 4. Default URL (unset) is allowlisted and used.
rm -rf "$CODEX_FORK_DIR" "$GIT_CALLS"
codex_fork_main_revision >/dev/null 2>&1
grep -q "clone --branch main --single-branch https://github.com/mikaeltorni/codex.git $CODEX_FORK_DIR" "$GIT_CALLS"

# 5. Existing checkout is reused without any pull.
rm -rf "$GIT_CALLS"
codex_fork_main_revision >/dev/null 2>"$test_root/out2"
if [ -f "$GIT_CALLS" ] && grep -q "pull" "$GIT_CALLS"; then
  echo "FAIL: existing checkout was pulled" >&2
  exit 1
fi
grep -q "without git pull" "$test_root/out2"

printf 'PASS: codex fork clone guard (allowlist, --single-branch, rev-parse verify, no pull)\n'

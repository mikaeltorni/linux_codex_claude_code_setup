#!/usr/bin/env bash
# Verify public discovery in the component installer.
set -euo pipefail
cd "$(dirname "$0")/.."
expected=$'antigravity_cli\tGoogle Antigravity CLI\ton\tCLIs'
bash install.sh --list-components | rg -Fx "$expected"

# A clean home must reject a corrupt download without publishing an executable.
cargo build --quiet --bin setup-component
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
mkdir -p "$fixture/bin" "$fixture/home"
cat > "$fixture/bin/curl" <<'STUB'
#!/usr/bin/env bash
printf 'corrupt archive\n' > "${@: -1}"
STUB
chmod +x "$fixture/bin/curl"
component="$PWD/target/debug/setup-component"
if PATH="$fixture/bin:$PATH" "$component" install antigravity_cli --home "$fixture/home" >"$fixture/output" 2>&1; then
    echo 'Corrupt artifact was accepted' >&2
    exit 1
fi
rg 'sha256 mismatch' "$fixture/output"
test ! -e "$fixture/home/.local/bin/agy"
if "$component" detect antigravity_cli --home "$fixture/home"; then
    echo 'Corrupt installation was detected as installed' >&2
    exit 1
fi
"$component" uninstall antigravity_cli --home "$fixture/home"

# The clean-home public command must use the managed update policy.
rg -F 'export AGY_CLI_DISABLE_AUTO_UPDATE=true' src/vendors.rs

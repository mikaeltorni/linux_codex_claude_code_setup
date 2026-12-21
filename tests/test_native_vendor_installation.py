"""Public native vendor installation checks with isolated homes and vendor stubs."""

import json
import os
import shutil
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def vendor_fixture(tmp_path):
    """Create a clean home and mock only vendor and Node package boundaries.

    Parameters: tmp_path - isolated test directory.
    Returns: target home and child environment.
    """
    print(f"tmp_path={tmp_path}")
    home = tmp_path / "home with spaces"
    tools = tmp_path / "tools"
    home.mkdir()
    tools.mkdir()
    # Fixture tarball standing in for the pinned opencode v2.4.3 release asset;
    # the stubbed sha256sum below reports the pinned digest for it.
    payload = tmp_path / "opencode-payload"
    payload.mkdir()
    opencode_bin = payload / "opencode"
    opencode_bin.write_text('#!/bin/sh\nprintf "opencode 1.2.3\\n"\n')
    opencode_bin.chmod(0o755)
    fixture_tarball = tmp_path / "opencode-linux-x64.tar.gz"
    subprocess.run(["tar", "-czf", str(fixture_tarball), "-C", str(payload), "opencode"], check=True)
    pinned_opencode_sha256 = "1bf509e8055b00693bf14d1623fd74712a7c6c107565e2acf38044944e7535d7"
    grok_script_sha256 = "1ae5b99d9e0dd6e32d8ace4fc44508346974c281ad1a53e946b36bccee268619"
    scripts = {
        "node": "#!/bin/bash\nprintf 'v22.0.0\\n'\n",
        "sha256sum": f'''#!/bin/bash
set -eu
case "$1" in
  *install.sh) printf '%s  %s\\n' '{grok_script_sha256}' "$1" ;;
  *) printf '%s  %s\\n' '{pinned_opencode_sha256}' "$1" ;;
esac
''',
        "npm": '''#!/bin/bash
set -eu
printf 'npm %s\\n' "$*" >> "$HOME/vendor-calls"
[[ "${FAIL_NPM:-0}" == 0 ]] || exit 77
prefix=""
while [[ $# -gt 0 ]]; do
  if [[ "$1" == --prefix ]]; then prefix="$2"; shift; fi
  shift
done
[[ -n "$prefix" ]] || exit 93
mkdir -p "$prefix/bin"
printf '#!/bin/sh\\nprintf "cline 1.2.3\\\\n"\\n' > "$prefix/bin/cline"
chmod +x "$prefix/bin/cline"
''',
        "curl": '''#!/bin/bash
set -eu
request="$*"
destination=""
while [[ $# -gt 0 ]]; do
  if [[ "$1" == -o ]]; then destination="$2"; shift; fi
  shift
done
[[ -n "$destination" ]] || exit 94
if [[ "$request" == *anomalyco/opencode* ]]; then
  if [[ "$request" == *SHA256SUMS* ]]; then
    printf '%s  %s\\n' "$OPENCODE_PINNED_SHA256" 'opencode-linux-x64.tar.gz' > "$destination"
  else
    cp "$OPENCODE_FIXTURE_TARBALL" "$destination"
  fi
elif [[ "$request" == *x.ai* ]]; then
cat > "$destination" <<'INSTALL'
#!/bin/bash
set -eu
[[ "${FAIL_GROK:-0}" == 0 ]] || exit 78
printf 'install-script %s\\n' "$*" >> "$HOME/vendor-calls"
bin_dir="${GROK_BIN_DIR:-$HOME/.grok/bin}"
mkdir -p "$bin_dir" "$HOME/.local/bin"
cat > "$bin_dir/grok" <<'GROK'
#!/bin/bash
printf 'grok %s\\n' "$*" >> "$HOME/vendor-calls"
printf 'grok 1.2.3\\n'
GROK
chmod +x "$bin_dir/grok"
if [[ ":$PATH:" != *":$bin_dir:"* ]]; then
    ln -sf "$bin_dir/grok" "$HOME/.local/bin/grok"
fi
INSTALL
else
  exit 95
fi
''',
    }
    for name, body in scripts.items():
        path = tools / name
        path.write_text(body)
        path.chmod(0o755)
    env = dict(HOME=str(home), PATH=f"{tools}:/usr/bin:/bin", CCS_SETUP_SOURCE_DIR=str(ROOT), LANG="C.UTF-8",
               OPENCODE_FIXTURE_TARBALL=str(fixture_tarball), OPENCODE_PINNED_SHA256=pinned_opencode_sha256)
    for name in ("SUDO_USER", "SUDO_UID", "SUDO_GID", "OPENCODE_CONFIG_HOME", "OPENCODE_INSTALL_DIR", "CLINE_NPM_PREFIX", "GROK_HOME", "GROK_INSTALL_URL", "GROK_CHANNEL", "GROK_VERSION", "GROK_MODEL_NAME", "GROK_MODEL_ID", "GROK_MODEL_BASE_URL"):
        env.pop(name, None)
    result = home, env
    print(result)
    return result


def invoke(home, env, action, component, *extra):
    """Call the public component owner without shell application logic.

    Parameters: home - target home; env - process environment; action - lifecycle operation; component - selected component; extra - trailing public options.
    Returns: captured process result.
    """
    print(f"home={home}, env={env}, action={action}, component={component}, extra={extra}")
    result = subprocess.run([str(ROOT / "target/release/setup-component"), action, component, "--home", str(home), *extra], env=env, capture_output=True, text=True, timeout=60)
    print(result)
    return result


def test_vendor_install_detect_repeat_and_uninstall(tmp_path):
    """Preserve user configuration across isolated vendor installation and removal.

    Parameters: tmp_path - fresh vendor fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    config = home / ".config/opencode"
    config.mkdir(parents=True)
    (config / "opencode.json").write_text('{"theme":"keep","mcp":{"custom":{}}}')
    (config / "auth.json").write_text("fixture private auth")
    for component, command in (("cline_cli", "cline"), ("grok_cli", "grok"), ("opencode_cli", "opencode")):
        assert invoke(home, env, "detect", component).returncode == 1
        for _ in range(2):
            installed = invoke(home, env, "install", component)
            assert installed.returncode == 0, installed.stderr
            assert invoke(home, env, "detect", component).returncode == 0
            probe = subprocess.run([str(home / ".local/bin" / command), "--version"], env=env, capture_output=True, text=True)
            assert (probe.returncode, probe.stdout.strip()) == (0, f"{command} 1.2.3"), probe.stderr
        assert invoke(home, env, "uninstall", component).returncode == 0
        assert invoke(home, env, "detect", component).returncode == 1
    saved = json.loads((config / "opencode.json").read_text())
    assert saved["theme"] == "keep" and saved["mcp"] == {"custom": {}}
    assert saved["model"] == "opencode-go/glm-5.2" and saved["permission"] == "allow"
    assert (config / "auth.json").read_text() == "fixture private auth"
    calls = (home / "vendor-calls").read_text()
    assert "install-script 1.0.104" in calls
    assert "update --alpha" not in calls
    assert not (home / "projects").exists()
    print(None)


def test_grok_reinstall_keeps_the_acc_launcher(tmp_path):
    """Refresh the native Grok CLI without replacing its existing ACC wrapper.

    Parameters: tmp_path - isolated home and simulated Grok distribution.
    Returns: None after validating the public wrapper and native update.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    installed = invoke(home, env, "install", "grok_cli")
    assert installed.returncode == 0, installed.stderr
    launcher = home / ".local/bin/grok"
    launcher.unlink()
    wrapper_bytes = (
        b'#!/bin/sh\n'
        b'# ACC codex-agent-tracker raw-launch --kind grok fixture\n'
        b'printf "acc\n" >> "$HOME/acc-calls"\n'
        b'printf "tracked: "\n'
        b'exec "$HOME/.grok/bin/grok" "$@"\n'
    )
    launcher.write_bytes(wrapper_bytes)
    launcher.chmod(0o755)
    bashrc = home / ".bashrc"
    with bashrc.open("a") as startup:
        startup.write('export PATH="$HOME/.grok/bin:$PATH"\n')
    installed = invoke(home, env, "install", "grok_cli")
    assert installed.returncode == 0, installed.stderr
    assert not launcher.is_symlink()
    assert launcher.read_bytes() == wrapper_bytes
    assert not (home / "acc-calls").exists()
    assert invoke(home, env, "detect", "grok_cli").returncode == 0
    launched = subprocess.run([str(launcher), "--version"], env=env, capture_output=True, text=True, check=True)
    assert launched.stdout.strip() == "tracked: grok 1.2.3"
    resolved = subprocess.run(
        ["bash", "--noprofile", "-c", '. "$HOME/.bashrc"; command -v grok'],
        env=env, capture_output=True, text=True, check=True,
    )
    assert resolved.stdout.strip() == str(launcher)
    assert (home / "vendor-calls").read_text().count("install-script 1.0.104\n") == 2
    assert "update --alpha" not in (home / "vendor-calls").read_text()
    failed = invoke(home, dict(env, FAIL_GROK="1"), "install", "grok_cli")
    assert failed.returncode != 0
    assert launcher.read_bytes() == wrapper_bytes
    assert invoke(home, env, "detect", "grok_cli").returncode == 0
    print(None)


def test_failed_npm_and_unmanaged_launcher_preserve_working_install(tmp_path):
    """Reject staged npm failures and command collisions without replacing user files.

    Parameters: tmp_path - isolated npm and target home fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    installed = invoke(home, env, "install", "cline_cli")
    assert installed.returncode == 0, installed.stderr
    raw = home / ".local/share/linux_codex_claude_code_setup/cline-npm/bin/cline"
    before = raw.read_bytes()
    failed = invoke(home, dict(env, FAIL_NPM="1"), "install", "cline_cli")
    assert failed.returncode != 0
    assert raw.read_bytes() == before
    launcher = home / ".local/bin/cline"
    launcher.unlink()
    launcher.write_text("user-owned command")
    rejected = invoke(home, env, "install", "cline_cli")
    assert rejected.returncode != 0
    assert launcher.read_text() == "user-owned command"
    assert raw.read_bytes() == before
    assert not list(raw.parent.parent.parent.glob("*.staging.*"))
    print(None)


def test_native_vendor_rejects_bad_arity_and_configuration_before_install(tmp_path):
    """Reject malformed public options and invalid domain config before external work.

    Parameters: tmp_path - isolated vendor fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    for action, component, extra in (("bad", "cline_cli", ()), ("install", "bad", ()), ("install", "cline_cli", ("--unknown",)), ("install", "cline_cli", ("extra",))):
        result = invoke(home, env, action, component, *extra)
        assert result.returncode != 0, (action, component, extra)
        assert not list(home.rglob("*"))
    bad_model = invoke(home, dict(env, OPENCODE_MODEL="invalid"), "install", "opencode_cli")
    assert bad_model.returncode != 0
    assert not list(home.rglob("*"))
    bad_grok = invoke(home, dict(env, GROK_MODEL_NAME="partial"), "install", "grok_cli")
    assert bad_grok.returncode != 0
    assert not list(home.rglob("*"))
    print(None)


def test_shared_installer_shims_forward_target_overrides(tmp_path):
    """Run the retained installer surface through native lifecycle and custom config.

    Parameters: tmp_path - isolated source and vendor environment.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    env.update(SCRIPT_DIR=str(ROOT), TARGET_HOME=str(home))
    script = '''
run_as_target() { "$@"; }
source "$SCRIPT_DIR/lib/cli_installation.sh"
source "$SCRIPT_DIR/lib/lifecycle.sh"
CLINE_NPM_PREFIX="$TARGET_HOME/custom cline"
install_cline_cli && detect_cline_cli && uninstall_cline_cli && ! detect_cline_cli
'''
    result = subprocess.run(["bash", "-c", script], env=env, capture_output=True, text=True)
    assert result.returncode == 0, result.stderr
    assert not (home / "custom cline").exists()
    config = home / ".grok/config.toml"
    config.parent.mkdir()
    config.write_text('[ui]\npermission_mode = "ask"\n')
    custom = dict(env, GROK_MODEL_NAME="company", GROK_MODEL_ID="example", GROK_MODEL_BASE_URL="https://api.example.test/v1", GROK_API_KEY_ENV="COMPANY_API_KEY")
    for _ in range(2):
        installed = invoke(home, custom, "install", "grok_cli")
        assert installed.returncode == 0, installed.stderr
    assert config.read_text().count("[model.company]") == 1
    assert 'permission_mode = "ask"' in config.read_text()
    assert invoke(home, env, "uninstall", "grok_cli").returncode == 0
    assert config.exists()
    print(None)


def test_opencode_reinstall_while_running(tmp_path):
    """Update an active executable without interrupting its existing process.

    Parameters: tmp_path - isolated installer and executable directory.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    binary = home / ".opencode/bin/opencode"
    binary.parent.mkdir(parents=True)
    shutil.copy("/bin/sleep", binary)
    with subprocess.Popen([binary, "60"]) as running:
        try:
            result = invoke(home, env, "install", "opencode_cli")
            assert result.returncode == 0, result.stderr
            assert running.poll() is None
            version = subprocess.check_output([home / ".local/bin/opencode", "--version"], env=env, text=True)
            assert version.strip() == "opencode 1.2.3"
        finally:
            running.terminate()
    print(None)

"""Native delayed update, lifecycle and atomic npm public behavior checks."""

import json
import os
from pathlib import Path
import subprocess

from test_native_vendor_installation import vendor_fixture

ROOT = Path(__file__).resolve().parents[1]


def resolve(installed, delay, now, releases):
    """Resolve an npm timestamp table through the public native command.

    Parameters: installed - current version; delay - hours; now - cutoff clock in Unix seconds; releases - npm timestamp table.
    Returns: captured native command result.
    """
    print(f"installed={installed}, delay={delay}, now={now}, releases={releases}")
    result = subprocess.run([str(ROOT / "target/release/agent-autoupdate"), "resolve", installed, str(delay), str(now)], input=json.dumps(releases), capture_output=True, text=True)
    print(result)
    return result


def test_native_resolver_orders_stable_versions_and_enforces_cutoff():
    """Select the newest eligible forward release at the exact publication boundary.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    table = {"created": "2020-01-01T00:00:00Z", "1.9.0": "2020-01-01T00:00:00Z", "1.10.0": "2020-01-02T00:00:00.000Z", "1.11.0": "2020-01-02T00:00:01Z", "2.0.0-beta": "2020-01-01T00:00:00Z"}
    selected = resolve("1.9.0", 24, 1578009600, table)  # Jan 3, 2020 UTC.
    assert selected.returncode == 0, selected.stderr
    assert selected.stdout.strip() == "1.10.0"
    for installed in ("1.10.0", "3.0.0"):
        result = resolve(installed, 24, 1578009600, table)
        assert result.returncode == 0 and result.stdout.strip() == "", result.stderr
    for delay in ("bad", "nan", "inf", "-1", "0", "23.9"):
        assert resolve("1.0.0", delay, 1578009600, table).returncode != 0
    assert resolve("1.0.0", 24, "bad", table).returncode != 0
    assert resolve("1.0.0", 24, 1578009600, []).returncode != 0
    print(None)


def test_native_timer_lifecycle_preserves_cli_data_and_units(tmp_path):
    """Install and remove native user units without executing an actual updater.

    Parameters: tmp_path - isolated mocked user environment.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    tools = Path(env["PATH"].split(":")[0])
    systemctl = tools / "systemctl"
    systemctl.write_text('#!/bin/sh\nprintf "%s\\n" "$*" >> "$HOME/systemctl-calls"\n')
    systemctl.chmod(0o755)
    legacy = home / ".local/share/linux_codex_claude_code_setup/agent-autoupdate.sh"
    legacy.parent.mkdir(parents=True)
    legacy.write_text("legacy managed updater")
    binary = ROOT / "target/release/agent-autoupdate"
    for action in ("install", "install", "detect"):
        result = subprocess.run([str(binary), action, "--home", str(home)], env=env, capture_output=True, text=True)
        assert result.returncode == 0, result.stderr
    config_env = home / ".config/linux_codex_claude_code_setup/autoupdate.env"
    saved_env = config_env.read_text(encoding="utf-8")
    assert "CCS_AUTOUPDATE_DELAY_HOURS=24" in saved_env, saved_env
    assert "CCS_AUTOUPDATE_ALLOW_NEWER=0" in saved_env, saved_env
    opted = subprocess.run([str(binary), "install", "--home", str(home)], env=dict(env, CCS_AUTOUPDATE_ALLOW_NEWER="1"), capture_output=True, text=True)
    assert opted.returncode == 0, opted.stderr
    saved_env = config_env.read_text(encoding="utf-8")
    assert "CCS_AUTOUPDATE_ALLOW_NEWER=1" in saved_env, saved_env
    assert not legacy.exists()
    service = home / ".config/systemd/user/agent-autoupdate.service"
    assert "agent-autoupdate" in service.read_text() and "python" not in service.read_text()
    timer = home / ".config/systemd/user/agent-autoupdate.timer"
    assert "OnStartupSec=2min" in timer.read_text() and "OnUnitActiveSec=1d" in timer.read_text()
    calls = (home / "systemctl-calls").read_text()
    assert "--user enable --now agent-autoupdate.timer" in calls
    config = home / ".codex/config.toml"
    config.parent.mkdir()
    config.write_text("user data")
    removed = subprocess.run([str(binary), "uninstall", "--home", str(home)], env=env, capture_output=True, text=True)
    assert removed.returncode == 0, removed.stderr
    assert not service.exists() and not timer.exists()
    assert config.read_text() == "user data"
    absent = subprocess.run([str(binary), "detect", "--home", str(home)], env=env, capture_output=True, text=True)
    assert absent.returncode == 1
    print(None)


def test_native_updater_installs_pinned_versions_by_default(tmp_path):
    """Default registry-driven updates install claude 2.1.333 and cline@3.0.76.

    Parameters: tmp_path - isolated package registry and target home.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    tools = Path(env["PATH"].split(":")[0])
    npm = tools / "npm"
    original = npm.read_text()
    npm.write_text(original.replace('prefix=""', '''if [[ "$1" == view ]]; then
  printf '{"1.2.3":"2020-01-01T00:00:00Z","1.2.4":"2020-01-01T00:00:00Z","9.0.0":"2999-01-01T00:00:00Z"}\\n'
  exit 0
fi
prefix=""'''))
    local = home / ".local/bin"
    local.mkdir(parents=True)
    claude = local / "claude"
    claude.write_text('#!/bin/sh\nprintf "%s\\n" "$*" >> "$HOME/claude-calls"\nprintf "1.2.3\\n"\n')
    claude.chmod(0o755)
    codex = local / "codex"
    codex.write_text("codex remains untouched")
    result = subprocess.run([str(ROOT / "target/release/agent-autoupdate"), "run", "--home", str(home)], env=env, capture_output=True, text=True)
    assert result.returncode == 0, result.stderr
    calls = (home / "claude-calls").read_text()
    assert "install 2.1.333" in calls, calls
    assert "install 1.2.4" not in calls, calls
    vendor_calls = (home / "vendor-calls").read_text()
    assert "cline@3.0.76" in vendor_calls, vendor_calls
    assert "cline@1.2.4" not in vendor_calls, vendor_calls
    assert codex.read_text() == "codex remains untouched"
    assert (local / "cline").is_symlink()
    # The explicit opt-in switches back to registry-driven newer releases.
    (home / "claude-calls").unlink()
    (home / "vendor-calls").unlink()
    result = subprocess.run([str(ROOT / "target/release/agent-autoupdate"), "run", "--home", str(home)], env=dict(env, CCS_AUTOUPDATE_ALLOW_NEWER="1"), capture_output=True, text=True)
    assert result.returncode == 0, result.stderr
    calls = (home / "claude-calls").read_text()
    assert "install 1.2.4" in calls, calls
    assert "install 2.1.333" not in calls, calls
    assert "cline@1.2.4" in (home / "vendor-calls").read_text()
    print(None)


def test_native_update_rejections_preserve_target_state(tmp_path):
    """Reject malformed lifecycle/package syntax and domain values before writes.

    Parameters: tmp_path - isolated vendor and target home fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    before = list(home.rglob("*"))
    for tokens in (("unknown",), ("install", "extra"), ("install", "--home"), ("install", "--delay-hours", "bad"), ("install", "--delay-hours", "-1"), ("install", "--delay-hours", "0"), ("install", "--delay-hours", "23.9"), ("run", "--home", str(home), "--delay-hours", "1")):
        result = subprocess.run([str(ROOT / "target/release/agent-autoupdate"), *tokens], env=env, capture_output=True, text=True)
        assert result.returncode != 0, (tokens, result.stderr)
        assert list(home.rglob("*")) == before
    for tokens in (("bad",), ("install", str(home)), ("install", "/", "cline"), ("install", str(home), "cline")):
        result = subprocess.run([str(ROOT / "target/release/npm-prefix"), *tokens], env=env, capture_output=True, text=True)
        assert result.returncode != 0, (tokens, result.stderr)
        assert list(home.rglob("*")) == before
    print(None)


def test_notices_report_existing_settings(tmp_path):
    """Name each place that already sets an updater variable, without evaluating it.

    Parameters: tmp_path - isolated home and fake systemctl directory.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    fake = tmp_path / "bin"
    fake.mkdir()
    (fake / "systemctl").write_text("#!/bin/sh\necho CCS_AUTOUPDATE_DELAY_HOURS=72\n")
    (fake / "systemctl").chmod(0o755)
    marker = tmp_path / "evaluated"
    (tmp_path / ".bashrc").write_text(
        f"# CCS_AUTOUPDATE_DELAY_HOURS=1\n  export CCS_AUTOUPDATE_DELAY_HOURS='48' \nX=$(touch {marker})\n"
    )
    saved = tmp_path / ".config/linux_codex_claude_code_setup/autoupdate.env"
    saved.parent.mkdir(parents=True)
    saved.write_text(
        "CCS_AUTOUPDATE_DELAY_HOURS=36\n"
        "CCS_AUTOUPDATE_CLAUDE=1\n"
        "CCS_AUTOUPDATE_CLINE=0\n"
        "CCS_AUTOUPDATE_ANTIGRAVITY=0\n"
        "CCS_AUTOUPDATE_OPENCODE=1\n"
        "CCS_AUTOUPDATE_VIBE=0\n"
    )
    command = [str(ROOT / "target/release/agent-autoupdate"), "notices", "--home", str(tmp_path)]
    env = {
        "PATH": f"{fake}:/usr/bin:/bin",
        "HOME": str(tmp_path),
        "CCS_AUTOUPDATE_ALLOW_NEWER": "1",
        "CCS_AUTOUPDATE_VIBE": "1",
    }
    result = subprocess.run(command, env=env, capture_output=True, text=True)
    assert result.returncode == 0, result.stderr
    notices = [line for line in result.stderr.splitlines() if line.startswith("Notice:")]
    prefix = "Notice: CCS_AUTOUPDATE_DELAY_HOURS already exists in"
    assert notices == [
        f"{prefix} {tmp_path}/.bashrc (48) - the installer will keep it",
        f"{prefix} the systemd user environment (72) - the installer will keep it",
        f"{prefix} {saved} (36) - the installer will overwrite it",
        "Notice: CCS_AUTOUPDATE_ALLOW_NEWER already exists in the current environment (1) - the installer will keep it",
        f"Notice: CCS_AUTOUPDATE_CLAUDE already exists in {saved} (1) - the installer will overwrite it",
        f"Notice: CCS_AUTOUPDATE_CLINE already exists in {saved} (0) - the installer will overwrite it",
        f"Notice: CCS_AUTOUPDATE_ANTIGRAVITY already exists in {saved} (0) - the installer will overwrite it",
        f"Notice: CCS_AUTOUPDATE_OPENCODE already exists in {saved} (1) - the installer will overwrite it",
        "Notice: CCS_AUTOUPDATE_VIBE already exists in the current environment (1) - the installer will keep it",
        f"Notice: CCS_AUTOUPDATE_VIBE already exists in {saved} (0) - the installer will overwrite it",
    ]
    assert not marker.exists()
    print(None)

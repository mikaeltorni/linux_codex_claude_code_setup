"""Regression tests for target-home-safe Claude Code installation."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[1]

# Pinned sha256 of the official https://claude.ai/install.sh script bytes
# (verified live 2026-12-07); must match src/claude.rs.
CLAUDE_SCRIPT_SHA256 = "2c5506d110560bf618bbe88f678f2c2a0047c86a9c6585fc84976120b1de0b44"


def _write_executable(path: Path, body: str) -> None:
    """Write an executable test command at ``path``.

    Args:
        path: Destination command path.
        body: Complete shell-script contents.
    """

    path.write_text(body, encoding="utf-8")
    path.chmod(0o755)


def _write_sha256sum_stub(fake_bin: Path) -> None:
    """Write a sha256sum stub that reports the pin for the marked fixture download.

    The stub prints the pinned claude.ai/install.sh digest for downloads that
    carry the fixture marker and delegates every other file to the real
    coreutils sha256sum, so tampered content genuinely fails the pin.

    Args:
        fake_bin: Directory that is first on the test PATH.
    """

    _write_executable(
        fake_bin / "sha256sum",
        f"""#!/usr/bin/env bash
set -eu
if [[ -f "${{1:-}}" ]] && grep -q 'pinned-claude-installer' "$1"; then
  printf '%s  %s\\n' '{CLAUDE_SCRIPT_SHA256}' "$1"
else
  exec /usr/bin/sha256sum "$@"
fi
""",
    )


def test_claude_install_never_reuses_binary_outside_target_home(tmp_path: Path) -> None:
    """A sandbox install must not update Claude from an inherited host PATH."""

    target_home = tmp_path / "target-home"
    target_home.mkdir()
    fake_bin = tmp_path / "fake-bin"
    external_bin = tmp_path / "external-bin"
    fake_bin.mkdir()
    external_bin.mkdir()
    external_log = tmp_path / "external-claude.log"
    sandbox_log = tmp_path / "sandbox-claude.log"

    _write_executable(
        external_bin / "claude",
        """#!/usr/bin/env bash
printf '%s\n' "$*" >>"$CLAUDE_EXTERNAL_LOG"
exit 99
""",
    )
    _write_sha256sum_stub(fake_bin)
    _write_executable(
        fake_bin / "curl",
        """#!/usr/bin/env bash
destination=""
while [[ $# -gt 0 ]]; do
  if [[ "$1" == -o ]]; then destination="$2"; shift; fi
  shift
done
cat >"$destination" <<'INSTALLER'
# pinned-claude-installer
#!/usr/bin/env bash
set -euo pipefail
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/claude/versions"
printf '%s\\n' "$*" >>"$HOME/claude-installer-args"
cat >"$HOME/.local/share/claude/versions/test-version" <<'CLAUDE'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$CLAUDE_SANDBOX_LOG"
CLAUDE
chmod +x "$HOME/.local/share/claude/versions/test-version"
ln -sf "$HOME/.local/share/claude/versions/test-version" "$HOME/.local/bin/claude"
INSTALLER
""",
    )

    shell = f"""
set -euo pipefail
source {REPO_ROOT / 'lib/cli_installation.sh'!s}
msg() {{ :; }}
log() {{ :; }}
run_as_target() {{ HOME="$TEST_TARGET_HOME" USER=tester LOGNAME=tester "$@"; }}
SCRIPT_DIR={REPO_ROOT!s}
TARGET_HOME="$TEST_TARGET_HOME"
install_claude_code
"""
    env = os.environ.copy()
    env.update(
        {
            "CLAUDE_EXTERNAL_LOG": str(external_log),
            "CLAUDE_SANDBOX_LOG": str(sandbox_log),
            "PATH": f"{fake_bin}:{external_bin}:/usr/bin:/bin",
            "TEST_TARGET_HOME": str(target_home),
        }
    )

    subprocess.run(["bash", "-c", shell], check=True, env=env, cwd=REPO_ROOT)

    claude_link = target_home / ".local/bin/claude"
    assert claude_link.exists()
    assert not external_log.exists(), "installer invoked Claude outside TARGET_HOME"
    assert (target_home / "claude-installer-args").read_text(encoding="utf-8").splitlines() == [
        "2.1.333"
    ], "the downloaded installer must run with the pinned version, never piped"
    assert sandbox_log.read_text(encoding="utf-8").splitlines() == [
        "install latest",
        "update",
    ]


def test_claude_install_refuses_a_script_sha256_mismatch(tmp_path: Path) -> None:
    """A downloaded installer that fails the pinned sha256 must never run.

    Args:
        tmp_path: Isolated pytest directory.
    """

    print(f"tmp_path={tmp_path}")
    target_home = tmp_path / "target-home"
    target_home.mkdir()
    fake_bin = tmp_path / "fake-bin"
    fake_bin.mkdir()
    _write_sha256sum_stub(fake_bin)
    _write_executable(
        fake_bin / "curl",
        """#!/usr/bin/env bash
destination=""
while [[ $# -gt 0 ]]; do
  if [[ "$1" == -o ]]; then destination="$2"; shift; fi
  shift
done
printf 'tampered installer\\n' >"$destination"
""",
    )
    shell = f"""
set -euo pipefail
source {REPO_ROOT / 'lib/cli_installation.sh'!s}
msg() {{ :; }}
log() {{ :; }}
run_as_target() {{ HOME="$TEST_TARGET_HOME" USER=tester LOGNAME=tester "$@"; }}
SCRIPT_DIR={REPO_ROOT!s}
TARGET_HOME="$TEST_TARGET_HOME"
install_claude_code
"""
    env = os.environ.copy()
    env.update(
        {
            "PATH": f"{fake_bin}:/usr/bin:/bin",
            "TEST_TARGET_HOME": str(target_home),
        }
    )
    result = subprocess.run(
        ["bash", "-c", shell], env=env, cwd=REPO_ROOT, capture_output=True, text=True
    )
    print(result)
    assert result.returncode != 0, result.stderr
    assert "sha256 mismatch" in result.stderr, result.stderr
    assert not (target_home / "claude-installer-args").exists()
    assert not (target_home / ".local/bin/claude").exists()
    print(None)


def test_claude_script_pin_is_a_plain_constant_in_rust() -> None:
    """The claude.ai/install.sh sha256 pin is a plain constant with one owner.

    Args: none.
    """

    print("parameters=none")
    cli = (REPO_ROOT / "lib/cli_installation.sh").read_text(encoding="utf-8")
    assert "claude.ai/install.sh" not in cli
    native = (REPO_ROOT / "src/claude.rs").read_text(encoding="utf-8")
    assert f'"{CLAUDE_SCRIPT_SHA256}"' in native
    print(None)


def test_claude_lifecycle_preserves_user_settings(tmp_path: Path) -> None:
    """Detect and uninstall use only the target launcher and keep user settings.

    Parameters: tmp_path - isolated target home.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    launcher = tmp_path / ".local/bin/claude"
    launcher.parent.mkdir(parents=True)
    settings = tmp_path / ".claude/settings.json"
    settings.parent.mkdir()
    settings.write_text(
        json.dumps({"theme": "dark", "env": {"CLAUDE_CODE_HIDE_ACCOUNT_INFO": "1", "KEEP": "x"}}),
        encoding="utf-8",
    )
    env = {"HOME": str(tmp_path), "PATH": "/usr/bin:/bin"}

    def run(action: str) -> int:
        """Run one lifecycle action.

        Parameters: action - public lifecycle operation.
        Returns: process exit status.
        """
        print(f"action={action}")
        result = subprocess.run(
            [str(REPO_ROOT / "target/release/setup-component"), action, "claude_code"],
            env=env, capture_output=True, text=True, check=False,
        )
        print(result)
        return result.returncode

    assert run("detect") == 1
    _write_executable(launcher, "#!/bin/sh\n")
    assert run("detect") == 0
    assert run("uninstall") == 0
    assert run("detect") == 1
    assert run("uninstall") == 0
    assert json.loads(settings.read_text(encoding="utf-8")) == {
        "theme": "dark", "env": {"KEEP": "x"},
    }
    print(None)

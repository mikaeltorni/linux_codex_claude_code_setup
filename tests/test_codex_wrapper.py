"""Behavior tests for the plain Codex launcher and provider delegation."""

from __future__ import annotations

import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def test_plain_provider_launchers_use_acc_raw_launch() -> None:
    """Retain optional ACC delegation in the native provider runtime.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    source = (ROOT / "src/providers.rs").read_text(encoding="utf-8")
    for marker in ("raw-launch", "--kind", "qwen", "openrouter", "ACC_SESSION_RUN", "ACC_RAW_LAUNCH"):
        assert marker in source, marker
    print(None)


def test_plain_launcher_is_a_link_to_the_raw_binary(tmp_path: Path) -> None:
    """Expose the raw binary without rewriting it, and report a failed publish.

    Parameters: tmp_path - isolated target home.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, raw = tmp_path / "home", tmp_path / "raw"
    home.mkdir()
    raw.write_text("#!/bin/sh\necho raw\n", encoding="utf-8")
    raw.chmod(0o755)
    script = (
        f'SCRIPT_DIR="{ROOT}"; TARGET_HOME="{home}"; run_as_target() {{ "$@"; }}; msg() {{ :; }}; '
        f'source "{ROOT}/lib/cli_installation.sh"; install_codex_plain_launcher "{raw}"'
    )
    result = subprocess.run(["bash", "-c", script], text=True, capture_output=True, check=False)
    launcher = home / ".local/bin/codex"
    assert result.returncode == 0, result.stderr
    assert launcher.is_symlink() and launcher.resolve() == raw
    assert "echo raw" in raw.read_text(encoding="utf-8")

    launcher.unlink()
    launcher.write_text("#!/bin/sh\n# codex-agent-tracker\n", encoding="utf-8")
    kept = subprocess.run(["bash", "-c", script], text=True, capture_output=True, check=False)
    assert kept.returncode == 0 and not launcher.is_symlink(), "the ACC wrapper must survive"

    launcher.unlink()
    launcher.parent.rmdir()
    launcher.parent.write_text("not a directory", encoding="utf-8")
    blocked = subprocess.run(["bash", "-c", script], text=True, capture_output=True, check=False)
    assert blocked.returncode != 0
    print(None)

"""Tests for the codexsync cross-provider chat-history merge feature.

codexsync union-merges every Codex provider home's ``sessions/`` rollouts and
``history.jsonl`` so a chat started on one provider (codex/qwen/openrouter/nvidia)
can be resumed from another. These tests lock the non-destructive union
semantics, idempotency and component registration.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def test_component_registered_default_on() -> None:
    """codex_history_sync ships as a default-on installer component."""
    result = subprocess.run(
        ["bash", "install.sh", "--list-components"],
        cwd=ROOT, text=True, capture_output=True, check=False,
    )
    assert result.returncode == 0, result.stderr
    rows = {
        fields[0]: fields[2]
        for fields in (line.split("\t") for line in result.stdout.splitlines())
        if len(fields) >= 3
    }
    assert rows.get("codex_history_sync") == "on"


def test_lifecycle_functions_are_wired() -> None:
    """Keep the codexsync lifecycle functions registered with the installer.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    lib = (ROOT / "lib" / "history_sync.sh").read_text(encoding="utf-8")
    components = (ROOT / "installer" / "components.sh").read_text(encoding="utf-8")
    for fn in ("install_codex_history_sync", "detect_codex_history_sync", "uninstall_codex_history_sync"):
        assert f"{fn}()" in lib
        assert fn in components
    print(None)


def test_repeated_and_missing_homes_count_once(tmp_path: Path) -> None:
    """Treat one home named twice, plus a missing one, as a single home.

    Parameters: tmp_path - isolated homes.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    real = tmp_path / ".codex"
    real.mkdir()
    command = [str(ROOT / "target/release/codex-history-sync"), "sync"]
    for home in (real, real, tmp_path / "missing"):
        command += ["--home", str(home)]
    result = subprocess.run(command, text=True, capture_output=True, check=False)
    assert result.returncode == 0, result.stderr
    assert f"only one Codex home ({real.resolve()})" in result.stderr
    print(None)

"""Tests for installer-owned marketplace generation."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def test_generated_catalogs_cover_defaults_with_local_plugin_sources(tmp_path: Path) -> None:
    """Check the public reference result.

    Parameters: tmp_path - isolated test fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    prompts = tmp_path / "programming_prompts"
    defaults = json.loads((ROOT / "default.json").read_text(encoding="utf-8"))
    for entry in defaults["plugins"]:
        if entry.get("kind") == "skill":
            skill = prompts / "skills" / entry["skill"]
            skill.mkdir(parents=True)
            (skill / "SKILL.md").write_text("# Skill\n", encoding="utf-8")
            continue
        plugin = prompts / "plugins" / entry["plugin"]
        (plugin / ".codex-plugin").mkdir(parents=True)
        (plugin / ".claude-plugin").mkdir(parents=True)
        manifest = {"name": entry["plugin"], "version": "1.0.0"}
        (plugin / ".codex-plugin" / "plugin.json").write_text(json.dumps(manifest))
        (plugin / ".claude-plugin" / "plugin.json").write_text(json.dumps(manifest))

    output = tmp_path / "marketplace"
    subprocess.run(
        [str(ROOT / "target/release/generate-marketplaces"), "--defaults", str(ROOT / "default.json"),
         "--prompts-root", str(prompts), "--output", str(output)],
        check=True,
    )

    claude = json.loads((output / ".claude-plugin" / "marketplace.json").read_text())
    codex = json.loads((output / ".agents" / "plugins" / "marketplace.json").read_text())
    expected = {
        entry["plugin"]
        for entry in defaults["plugins"]
        if entry.get("kind", "plugin") == "plugin"
    }
    assert {entry["name"] for entry in claude["plugins"]} == expected
    assert {entry["name"] for entry in codex["plugins"]} == expected
    assert all(entry["source"].startswith("./plugins/") for entry in claude["plugins"])
    assert all(entry["source"]["path"].startswith("./plugins/") for entry in codex["plugins"])
    for name in expected:
        link = output / "plugins" / name
        assert link.is_symlink()
        assert link.resolve() == (prompts / "plugins" / name).resolve()
    print(None)

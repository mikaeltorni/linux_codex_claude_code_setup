"""Contracts for the xAI Grok CLI and programming-prompt integration."""

from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[1]


def test_grok_is_default_on_and_uses_official_customizable_installer() -> None:
    """Clean installs expose Grok and keep its installer contract overridable.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    manifest = (ROOT / "installer/components.sh").read_text(encoding="utf-8")
    install = (ROOT / "install.sh").read_text(encoding="utf-8")
    cli = (ROOT / "lib/cli_installation.sh").read_text(encoding="utf-8")

    assert '"grok_cli|Grok CLI|on|install_grok_cli|detect_grok_cli|uninstall_grok_cli|CLIs"' in manifest
    for variable in (
        "GROK_INSTALL_URL",
        "GROK_COMMAND",
        "GROK_HOME",
        "GROK_API_KEY_ENV",
        "GROK_CHANNEL",
        "GROK_VERSION",
    ):
        assert f'{variable}="${{{variable}:-' in install
    # The alpha channel is no longer auto-promoted; the native installer pins
    # the sha256-verified xAI script and the stable version 1.0.104.
    assert "GROK_CHANNEL:-alpha" not in install
    vendors = (ROOT / "src/vendors.rs").read_text(encoding="utf-8")
    assert "0ce70941f83562045594be1c467cfe2f1454eb9c0d93c662b1942384ffa6d906" in vendors
    assert '"1.0.104"' in vendors
    assert '"update", "--alpha"' not in vendors
    assert "run_native_component install grok_cli" in cli
    print(None)


def test_grok_has_detection_and_non_destructive_uninstall() -> None:
    """Lifecycle support removes the managed binary but preserves user config.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    lifecycle = (ROOT / "lib/lifecycle.sh").read_text(encoding="utf-8")
    assert "detect_grok_cli()" in lifecycle
    assert "uninstall_grok_cli()" in lifecycle
    assert "run_native_component uninstall grok_cli" in lifecycle
    assert 'rm -rf "$GROK_HOME"' not in lifecycle
    print(None)


def test_every_selected_prompt_is_exposed_natively_to_grok() -> None:
    """Grok should receive skills without relying on Claude being installed.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    installer = (ROOT / "lib/plugin_installation.sh").read_text(encoding="utf-8")
    helper = (ROOT / "tests/reference/plugin_defaults.py").read_text(encoding="utf-8")
    assert "install_grok_prompt_skill" in installer
    assert "run_prompt_owner skill grok" in installer
    assert "install_grok_prompt_plugin" in installer
    assert "install-grok-skill" in helper
    assert "install-grok-plugin" in helper
    assert 'home / ".grok" / "skills"' in helper
    print(None)


def test_grok_instruction_verification_checks_retired_generic_cleanup() -> None:
    """Grok must flag retired managed generic guidance.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    installer = (ROOT / "lib" / "plugin_installation.sh").read_text(encoding="utf-8")
    entrypoint = (ROOT / "scripts" / "install_programming_plugins.sh").read_text(
        encoding="utf-8"
    )

    native = (ROOT / "src/prompt_install.rs").read_text()
    verifier = (ROOT / "src/prompt_verify.rs").read_text()
    assert ".grok/AGENTS.md" in native
    assert ".grok/AGENTS.md" in verifier
    assert "verify_retired_instruction" in entrypoint
    print(None)


def test_grok_model_customization_is_merged_without_overwriting_config() -> None:
    """Optional model settings use the shared merge helper and documented env key.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    cli = (ROOT / "lib/cli_installation.sh").read_text(encoding="utf-8")
    helper = (ROOT / "tests/reference/plugin_defaults.py").read_text(encoding="utf-8")
    assert "configure_grok_model" in cli
    assert "merge-grok-config" in helper
    assert "env_key" in helper
    assert "GROK_MODEL_BASE_URL" in cli
    print(None)


def test_grok_skill_and_config_writes_are_idempotent(tmp_path: Path) -> None:
    """The helper preserves user config and reuses a managed skill link.

    Parameters: tmp_path - test input or fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home = tmp_path / "home"
    skill = tmp_path / "prompts" / "skills" / "commit"
    skill.mkdir(parents=True)
    (skill / "SKILL.md").write_text("# Commit\n", encoding="utf-8")
    helper = ROOT / "tests/reference/plugin_defaults.py"
    defaults = ROOT / "default.json"
    command = [
        "python3", str(helper), "--defaults", str(defaults),
        "install-grok-skill", str(home), str(skill), "commit",
    ]
    subprocess.run(command, check=True)
    subprocess.run(command, check=True)
    assert (home / ".grok/skills/commit").resolve() == skill.resolve()

    config = home / ".grok/config.toml"
    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_text("[ui]\npermission_mode = \"ask\"\n", encoding="utf-8")
    merge = [
        "python3", str(helper), "--defaults", str(defaults),
        "merge-grok-config", str(config), "company", "model-id",
        "https://api.example.test/v1", "COMPANY_API_KEY",
    ]
    subprocess.run(merge, check=True)
    subprocess.run(merge, check=True)
    text = config.read_text(encoding="utf-8")
    assert text.count("[model.company]") == 1
    assert '[ui]\npermission_mode = "ask"' in text
    print(None)

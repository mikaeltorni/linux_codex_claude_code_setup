"""The release ships native helpers and no Python runtime."""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def test_scripts_ship_no_python():
    """Ship no Python in the runtime scripts.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    assert not list((ROOT / "scripts").glob("*.py"))
    print(None)


def test_installed_runtime_uses_native_helpers():
    """Require the installed updater and npm publication shims to avoid interpreters.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    for name in ("agent-autoupdate.sh",):
        body = (ROOT / "assets" / name).read_text()
        assert "python3" not in body, name
    for name in ("setup-install", "setup-component", "agent-instances", "setup-preferences", "agent-autoupdate", "npm-prefix"):
        assert (ROOT / "src/bin" / f"{name}.rs").is_file(), name
    print(None)

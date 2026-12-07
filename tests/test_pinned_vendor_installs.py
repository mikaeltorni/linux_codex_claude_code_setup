"""Audit regression tests: pinned vendor installs, no remote-script pipes, sha256 pins."""

from __future__ import annotations

import os
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Every file that downloads or executes a remote installer artifact.
INSTALL_PATH_FILES = [
    "lib/cli_installation.sh",
    "lib/setup_generators.sh",
    "scripts/bootstrap_native.sh",
    "assets/codex_fork_install.sh",
    "install.sh",
    "src/vendors.rs",
    "src/standalone.rs",
    "src/integrity.rs",
    "src/npm_prefix.rs",
]

# A remote payload piped straight into a shell (the audited CRITICAL pattern).
REMOTE_PIPE = re.compile(r"(curl|wget)[^|\n]*\|\s*(ba|z|)sh\b|https?://\S+\s*\|\s*(ba|z|)sh\b")
# Unpinned installer URLs fetched by curl/wget in install paths.
UNPINNED_FETCH = re.compile(r"(curl|wget)[^\n]*?(sh\.rustup\.rs|astral\.sh|opencode\.ai/install)")

UV_SHA256 = "bf65ac1a0af10f92c522d91ac096c7c0a39657647b155577e7836c2cbbb4526c"
OPENCODE_SHA256 = "1bf509e8055b00693bf14d1623fd74712a7c6c107565e2acf38044944e7535d7"
RUSTUP_SHA256 = "b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55"
GROK_SCRIPT_SHA256 = "1ae5b99d9e0dd6e32d8ace4fc44508346974c281ad1a53e946b36bccee268619"
CLAUDE_SCRIPT_SHA256 = "2c5506d110560bf618bbe88f678f2c2a0047c86a9c6585fc84976120b1de0b44"


def test_no_remote_script_pipes_remain_in_install_paths() -> None:
    """No install path may pipe a remote script into bash/sh anymore.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    for relative in INSTALL_PATH_FILES:
        text = (ROOT / relative).read_text(encoding="utf-8")
        for lineno, line in enumerate(text.splitlines(), 1):
            assert not REMOTE_PIPE.search(line), f"{relative}:{lineno}: {line}"
    print(None)


def test_no_unpinned_installer_urls_are_fetched() -> None:
    """sh.rustup.rs, astral.sh and opencode.ai/install are never curl-fetched.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    for relative in INSTALL_PATH_FILES:
        text = (ROOT / relative).read_text(encoding="utf-8")
        for lineno, line in enumerate(text.splitlines(), 1):
            assert not UNPINNED_FETCH.search(line), f"{relative}:{lineno}: {line}"
    print(None)


def test_pinned_version_constants_are_present() -> None:
    """Pinned vendor versions and sha256 digests are fixed in source.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    vendors = (ROOT / "src/vendors.rs").read_text(encoding="utf-8")
    for needle in (
        '"0.13.10"',
        UV_SHA256,
        "github.com/astral-sh/uv/releases/download",
        '"v2.4.3"',
        '"opencode-linux-x64.tar.gz"',
        OPENCODE_SHA256,
        "github.com/anomalyco/opencode/releases/download",
        '"mistral-vibe==3.1.5"',
        '"cline@3.0.76"',
        '"https://x.ai/cli/install.sh"',
        GROK_SCRIPT_SHA256,
        '"1.0.104"',
    ):
        assert needle in vendors, needle
    assert '"update", "--alpha"' not in vendors
    standalone = (ROOT / "src/standalone.rs").read_text(encoding="utf-8")
    assert '"https://claude.ai/install.sh"' in standalone
    assert '"2.1.333"' in standalone
    assert CLAUDE_SCRIPT_SHA256 in standalone
    assert "require_sha256" in standalone
    cli = (ROOT / "lib/cli_installation.sh").read_text(encoding="utf-8")
    assert "mktemp" in cli
    assert 'https://claude.ai/install.sh -o "$claude_installer"' in cli
    assert 'bash "$claude_installer" 2.1.333' in cli
    assert f"CLAUDE_INSTALL_SCRIPT_SHA256={CLAUDE_SCRIPT_SHA256}" in cli
    assert 'sha256sum "$claude_installer"' in cli
    assert "sha256 mismatch" in cli
    for relative in (
        "scripts/bootstrap_native.sh",
        "lib/setup_generators.sh",
        "assets/codex_fork_install.sh",
    ):
        text = (ROOT / relative).read_text(encoding="utf-8")
        assert "https://static.rust-lang.org/rustup/archive/" in text, relative
        assert '"1.29.3"' in text, relative
        assert RUSTUP_SHA256 in text, relative
        assert "sha256sum -c" in text, relative
        assert "--default-toolchain stable --profile minimal" in text, relative
    print(None)


def test_sha256_verification_is_wired_and_fails_closed() -> None:
    """Rust and shell install paths verify sha256 and reject empty pins.

    Parameters: none.
    Returns: None.
    """
    print("parameters=none")
    integrity = (ROOT / "src/integrity.rs").read_text(encoding="utf-8")
    assert "pub(crate) fn require_sha256" in integrity
    assert "pub(crate) fn verify_sha256_hex" in integrity
    assert "pinned sha256 must be a non-empty 64-character hex digest" in integrity
    vendors = (ROOT / "src/vendors.rs").read_text(encoding="utf-8")
    assert "require_sha256" in vendors
    assert "verify_sha256_hex" in vendors
    for relative in (
        "scripts/bootstrap_native.sh",
        "lib/setup_generators.sh",
        "assets/codex_fork_install.sh",
    ):
        assert "sha256sum -c" in (ROOT / relative).read_text(encoding="utf-8"), relative
    print(None)


def _component() -> Path:
    """Locate the release component owner used by the other native tests.

    Parameters: none.
    Returns: path to target/release/setup-component.
    """
    print("parameters=none")
    result = ROOT / "target/release/setup-component"
    print(result)
    return result


def _invoke(home: Path, env: dict, component: str, *extra: str) -> subprocess.CompletedProcess:
    """Run the public component owner against an isolated home.

    Parameters: home - isolated target home; env - child environment; component - vendor id; extra - trailing options.
    Returns: captured process result.
    """
    print(f"home={home}, env={env}, component={component}, extra={extra}")
    result = subprocess.run(
        [str(_component()), "install", component, "--home", str(home), *extra],
        env=env, capture_output=True, text=True, timeout=60,
    )
    print(result)
    return result


def test_opencode_install_url_override_fails_closed(tmp_path: Path) -> None:
    """OPENCODE_INSTALL_URL cannot redirect the pinned opencode release download.

    Parameters: tmp_path - isolated pytest directory.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home = tmp_path / "home"
    home.mkdir()
    env = dict(os.environ, HOME=str(home), PATH="/usr/bin:/bin",
               OPENCODE_INSTALL_URL="https://evil.example/install")
    result = _invoke(home, env, "opencode_cli")
    assert result.returncode != 0, result.stderr
    assert "not supported" in result.stderr, result.stderr
    assert not list(home.rglob("*"))
    print(None)


def test_opencode_download_rejects_hash_mismatch(tmp_path: Path) -> None:
    """An opencode tarball that fails the pinned sha256 must be rejected.

    Parameters: tmp_path - isolated target home and download stub.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home = tmp_path / "home"
    home.mkdir()
    tools = tmp_path / "tools"
    tools.mkdir()
    curl = tools / "curl"
    curl.write_text(
        "#!/bin/sh\nset -eu\nrequest=\"$*\"\n"
        "while [ \"$1\" != -o ]; do shift; done\n"
        "case \"$request\" in\n"
        "  *SHA256SUMS*)\n"
        "    zeros=$(printf '0%.0s' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64)\n"
        "    printf '%s  %s\\n' \"$zeros\" 'opencode-linux-x64.tar.gz' > \"$2\"\n"
        "    ;;\n"
        "  *)\n"
        "    printf 'tampered payload\\n' > \"$2\"\n"
        "    ;;\n"
        "esac\n"
    )
    curl.chmod(0o755)
    env = dict(os.environ, HOME=str(home), PATH=f"{tools}:/usr/bin:/bin")
    result = _invoke(home, env, "opencode_cli")
    assert result.returncode != 0, result.stderr
    assert "sha256 mismatch" in result.stderr, result.stderr
    assert not (home / ".opencode").exists()
    assert not (home / ".local/bin/opencode").exists()
    assert not list((home / ".cache").rglob("vendor.staging.*")) if (home / ".cache").exists() else True
    print(None)


def test_grok_install_url_override_fails_closed(tmp_path: Path) -> None:
    """GROK_INSTALL_URL cannot redirect the sha256-pinned xAI installer download.

    Parameters: tmp_path - isolated pytest directory.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home = tmp_path / "home"
    home.mkdir()
    env = dict(os.environ, HOME=str(home), PATH="/usr/bin:/bin",
               GROK_INSTALL_URL="https://evil.example/install")
    result = _invoke(home, env, "grok_cli")
    assert result.returncode != 0, result.stderr
    assert "not supported" in result.stderr, result.stderr
    assert not list(home.rglob("*"))
    print(None)


def test_grok_channel_and_version_overrides_fail_closed(tmp_path: Path) -> None:
    """GROK_CHANNEL=alpha and GROK_VERSION overrides are rejected, not honored.

    Parameters: tmp_path - isolated pytest directory.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home = tmp_path / "home"
    home.mkdir()
    for extra in ({"GROK_CHANNEL": "alpha"}, {"GROK_VERSION": "9.9.9"}):
        env = dict(os.environ, HOME=str(home), PATH="/usr/bin:/bin", **extra)
        result = _invoke(home, env, "grok_cli")
        assert result.returncode != 0, (extra, result.stderr)
        assert "not supported" in result.stderr, result.stderr
    assert not list(home.rglob("*"))
    print(None)


def test_grok_download_rejects_hash_mismatch(tmp_path: Path) -> None:
    """A grok installer script that fails the pinned sha256 must be rejected.

    Parameters: tmp_path - isolated target home and download stub.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home = tmp_path / "home"
    home.mkdir()
    tools = tmp_path / "tools"
    tools.mkdir()
    curl = tools / "curl"
    curl.write_text(
        "#!/bin/sh\nset -eu\nrequest=\"$*\"\n"
        "while [ \"$1\" != -o ]; do shift; done\n"
        "case \"$request\" in\n"
        "  *x.ai*) printf 'tampered installer\\n' > \"$2\" ;;\n"
        "  *) exit 95 ;;\n"
        "esac\n"
    )
    curl.chmod(0o755)
    sha = tools / "sha256sum"
    zeros = "0" * 64
    sha.write_text(
        "#!/bin/sh\nset -eu\nprintf '%s  %s\\n' \""
        + zeros
        + "\" \"$1\"\n"
    )
    sha.chmod(0o755)
    env = dict(os.environ, HOME=str(home), PATH=f"{tools}:/usr/bin:/bin")
    env.pop("GROK_INSTALL_URL", None)
    env.pop("GROK_CHANNEL", None)
    env.pop("GROK_VERSION", None)
    result = _invoke(home, env, "grok_cli")
    assert result.returncode != 0, result.stderr
    assert "sha256 mismatch" in result.stderr, result.stderr
    assert not (home / ".grok").exists()
    assert not (home / ".local/bin/grok").exists()
    cache = home / ".cache"
    assert not list(cache.rglob("vendor.staging.*")) if cache.exists() else True
    print(None)


def test_cline_install_uses_the_pinned_npm_spec(tmp_path: Path) -> None:
    """The native Cline install must pass cline@3.0.76 to npm.

    Parameters: tmp_path - isolated target home and npm stub.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home = tmp_path / "home"
    home.mkdir()
    tools = tmp_path / "tools"
    tools.mkdir()
    (tools / "node").write_text("#!/bin/sh\nprintf 'v22.0.0\\n'\n")
    (tools / "node").chmod(0o755)
    npm = tools / "npm"
    npm.write_text(
        "#!/bin/bash\nset -eu\nprintf 'npm %s\\n' \"$*\" >> \"$HOME/npm-calls\"\n"
        "prefix=''\nwhile [[ $# -gt 0 ]]; do\n"
        "  if [[ \"$1\" == --prefix ]]; then prefix=\"$2\"; shift; fi\n  shift\ndone\n"
        "mkdir -p \"$prefix/bin\"\nprintf '#!/bin/sh\\n' > \"$prefix/bin/cline\"\nchmod +x \"$prefix/bin/cline\"\n"
    )
    npm.chmod(0o755)
    env = dict(os.environ, HOME=str(home), PATH=f"{tools}:/usr/bin:/bin")
    env.pop("CLINE_NPM_PREFIX", None)
    result = _invoke(home, env, "cline_cli")
    assert result.returncode == 0, result.stderr
    calls = (home / "npm-calls").read_text(encoding="utf-8")
    assert "cline@3.0.76" in calls, calls
    assert " -- cline" not in calls.replace("cline@3.0.76", ""), calls
    print(None)

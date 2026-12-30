"""Native standalone provider setup and launch behavior without ACC or live APIs."""

import json
import os
from pathlib import Path
import subprocess
import tomllib

from test_native_vendor_installation import vendor_fixture

ROOT = Path(__file__).resolve().parents[1]


def provider_fixture(tmp_path):
    """Seed an installed native CLI boundary and isolated user tools.

    Parameters: tmp_path - isolated target directory.
    Returns: home and process environment with no real authentication data.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    prefix = home / ".local/share/linux_codex_claude_code_setup/npm"
    (prefix / "bin").mkdir(parents=True)
    raw = prefix / "bin/codex"
    raw.write_text('''#!/usr/bin/python3
import json, os, sys
print(json.dumps({"args":sys.argv[1:],"home":os.environ.get("CODEX_HOME"),"has_key":os.environ.get("OPENROUTER_API_KEY")=="fixture-key","path":os.environ.get("PATH")}))
sys.exit(int(os.environ.get("FIXTURE_EXIT", "0")))
''')
    raw.chmod(0o755)
    (prefix / "codex-fork-revision").write_text("fixture-revision\n")
    (prefix / "bin/codex-code-mode-host").write_text("host fixture")
    (prefix / "bin/codex-code-mode-host").chmod(0o755)
    result = home, env
    print(result)
    return result


def invoke(home, env, action, kind, *extra):
    """Invoke a provider lifecycle request through its public native entrypoint.

    Parameters: home - target home; env - isolated environment; action - lifecycle action; kind - qwen or openrouter; extra - optional tokens.
    Returns: captured CLI result.
    """
    print(f"home={home}, env={env}, action={action}, kind={kind}, extra={extra}")
    result = subprocess.run([str(ROOT / "target/release/setup-provider"), action, kind, "--home", str(home), *extra], env=env, capture_output=True, text=True)
    print(result)
    return result


def test_native_providers_install_repeat_launch_and_preserve_user_state(tmp_path):
    """Preserve user TOML while providing isolated models and a native launch path.

    Parameters: tmp_path - isolated provider installation.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = provider_fixture(tmp_path)
    for kind, alias, config_name, model in (("qwen", "qwen", ".codex-qwen", "qwen4-35b-a3b"), ("openrouter", "openr", ".codex-openrouter", "stealth/ox-alpha")):
        assert invoke(home, env, "detect", kind).returncode == 1
        cfg = home / config_name
        cfg.mkdir()
        (cfg / "config.toml").write_text('unrelated = "keep"\n[features]\ncustom = true\n')
        for iteration in range(2):
            main = home / ".local/share/linux_codex_claude_code_setup/npm"
            (main / "codex-fork-revision").write_text(f"fixture-revision-{iteration}\n")
            installed = invoke(home, env, "install", kind)
            assert installed.returncode == 0, installed.stderr
            assert invoke(home, env, "detect", kind).returncode == 0
            prefix = home / f".local/codex-{kind}"
            assert (prefix / "codex-fork-revision").read_bytes() == (main / "codex-fork-revision").read_bytes()
            assert (prefix / "bin/codex").read_bytes() == (main / "bin/codex").read_bytes()
        saved = tomllib.loads((cfg / "config.toml").read_text())
        assert saved["unrelated"] == "keep" and saved["features"]["custom"] is True
        assert saved["model"] == model and saved["tui"]["status_line"]
        assert saved["model_context_window"] == 131072
        assert saved["model_auto_compact_token_limit"] == 114688
        catalog = json.loads((cfg / "model-catalog.json").read_text())
        assert catalog["models"][0]["slug"] == model
        assert catalog["models"][0]["context_window"] == 131072
        launched = subprocess.run([str(home / ".local/bin" / alias), "resume", "a b"], env=dict(env, OPENROUTER_API_KEY="fixture-key", FIXTURE_EXIT="19"), capture_output=True, text=True, cwd=tmp_path)
        assert launched.returncode == 19, launched.stderr
        data = json.loads(launched.stdout)
        assert data["home"] == str(cfg)
        assert data["args"][-2:] == ["resume", "a b"]
        if kind == "qwen":
            assert f'model="{model}"' in data["args"]
        else:
            assert model in data["args"]
            assert data["has_key"]
        removed = invoke(home, env, "uninstall", kind)
        assert removed.returncode == 0, removed.stderr
        assert (cfg / "config.toml").exists()
        assert invoke(home, env, "detect", kind).returncode == 1
    print(None)



def test_standalone_qwen_exec_keeps_the_configured_local_model(tmp_path):
    """Launch a small local model through the installed standalone alias.

    Parameters: tmp_path - isolated home and model configuration.
    Returns: None after verifying provider, model, and original exec arguments.
    """
    print(f"tmp_path={tmp_path}")
    home, env = provider_fixture(tmp_path)
    env["QWEN_CODEX_LMSTUDIO_MODEL"] = "qwen3.5-0.8b"
    installed = invoke(home, env, "install", "qwen")
    assert installed.returncode == 0, installed.stderr
    for options in (["exec", "hello"], ["exec", "--model", "custom-local-model", "hello"]):
        launched = subprocess.run(
            [str(home / ".local/bin/qwen"), *options],
            env=env,
            capture_output=True,
            text=True,
            cwd=tmp_path,
        )
        assert launched.returncode == 0, launched.stderr
        arguments = json.loads(launched.stdout)["args"]
        assert "--oss" not in arguments, arguments
        assert 'model_provider="lmstudio"' in arguments, arguments
        assert 'model="qwen3.5-0.8b"' in arguments, arguments
        assert arguments[-len(options):] == options
    print(None)


def test_native_provider_missing_key_and_invalid_input_preserve_files(tmp_path):
    """Reject malformed lifecycle syntax and missing credentials before runtime writes.

    Parameters: tmp_path - isolated CLI and target environment.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = provider_fixture(tmp_path)
    for action, kind, extra in (("bad", "qwen", ()), ("install", "bad", ()), ("install", "qwen", ("--bad",)), ("install", "qwen", ("extra",))):
        result = invoke(home, env, action, kind, *extra)
        assert result.returncode != 0
        assert not (home / ".config").exists()
    assert invoke(home, env, "install", "openrouter").returncode == 0
    cfg = home / ".codex-openrouter/config.toml"
    before = cfg.read_bytes()
    rejected = subprocess.run([str(home / ".local/bin/openr"), "hello"], env=env, capture_output=True, text=True, cwd=tmp_path)
    assert rejected.returncode != 0 and "OPENROUTER_API_KEY" in rejected.stderr
    assert cfg.read_bytes() == before
    key_file = home / ".config/openrouter.env"
    key_file.write_text('OPENROUTER_API_KEY="fixture-key"\n')
    launched = subprocess.run([str(home / ".local/bin/openr"), "hello"], env=env, capture_output=True, text=True, cwd=tmp_path)
    assert launched.returncode == 0, launched.stderr
    assert json.loads(launched.stdout)["has_key"]
    assert "fixture-key" not in launched.stderr
    print(None)


def test_native_provider_reads_the_canonical_status_bar_checkout(tmp_path):
    """Prefer the renamed owner while retaining a former local checkout.

    Parameters: tmp_path - isolated installation and synthetic status bar.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = provider_fixture(tmp_path)
    env.pop("CLAUDE_CODE_STATUS_BAR_DIR", None)
    config = home / ".codex-qwen/config.toml"
    for owner in ("claude_code_status_bar", "linux_coding_agents_status_bar"):
        tool = home / "projects" / owner / "target/release/status-bar-tools"
        tool.parent.mkdir(parents=True)
        tool.write_text(f"#!/bin/sh\nprintf '[\"{owner}\"]\\n'\n")
        tool.chmod(0o755)
        result = invoke(home, env, "install", "qwen")
        assert result.returncode == 0, result.stderr
        assert tomllib.loads(config.read_text())["tui"]["status_line"] == [owner]
    print(None)


def test_native_provider_waits_for_reinstall_and_can_delegate_to_acc(tmp_path):
    """Retain bounded replacement waiting and optional ACC raw-launch integration.

    Parameters: tmp_path - isolated provider and dispatcher fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    import threading
    home, env = provider_fixture(tmp_path)
    assert invoke(home, env, "install", "qwen").returncode == 0
    raw = home / ".local/codex-qwen/bin/codex"
    before = raw.read_bytes()
    raw.unlink()
    timer = threading.Timer(0.2, lambda: (raw.write_bytes(before), raw.chmod(0o755)))
    timer.start()
    launched = subprocess.run([str(home / ".local/bin/qwen"), "hello"], env=env, capture_output=True, text=True, timeout=15)
    timer.join()
    assert launched.returncode == 0, launched.stderr
    assert json.loads(launched.stdout)["args"][-1] == "hello"
    acc = home / ".local/bin/agent-command-center"
    acc.write_text('#!/usr/bin/python3\nimport json,sys\nprint(json.dumps(sys.argv[1:]))\n')
    acc.chmod(0o755)
    delegated = subprocess.run([str(home / ".local/bin/qwen"), "a b"], env=env, capture_output=True, text=True)
    assert delegated.returncode == 0, delegated.stderr
    assert json.loads(delegated.stdout) == ["raw-launch", "--kind", "qwen", "--", str(home / ".local/bin/qwen"), "a b"]
    print(None)


def test_provider_rejects_malformed_profiles_before_copying_any_files(tmp_path):
    """Validate both Qwen TOML documents before installing or merging either one.

    Parameters: tmp_path - isolated native/provider configuration fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = provider_fixture(tmp_path)
    config = home / ".codex-qwen"
    config.mkdir()
    base = config / "config.toml"
    base.write_text('unrelated = "keep"\n')
    profile = config / "qwen.config.toml"
    profile.write_text("bad = [")
    result = invoke(home, env, "install", "qwen")
    assert result.returncode != 0
    assert base.read_text() == 'unrelated = "keep"\n'
    assert profile.read_text() == "bad = ["
    assert not (home / ".local/codex-qwen").exists()
    print(None)


def test_provider_bootstraps_missing_core_without_acc(tmp_path):
    """Use the native barebones installer when a standalone provider lacks Codex.

    Parameters: tmp_path - isolated Git/build/vendor boundaries.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = vendor_fixture(tmp_path)
    fork = tmp_path / "fork"
    (fork / "codex-rs").mkdir(parents=True)
    (fork / "codex-rs/Cargo.toml").write_text('[workspace]\nmembers=[]\n')
    (fork / ".gitignore").write_text('codex-rs/target/\n')
    for args in (("init", "-q", "-b", "main"), ("add", "."), ("-c", "user.name=test", "-c", "user.email=test@example.invalid", "commit", "-qm", "fixture")):
        result = subprocess.run(["git", *args], cwd=fork, env=env, capture_output=True, text=True)
        assert result.returncode == 0, result.stderr
    cargo = Path(env["PATH"].split(":")[0]) / "cargo"
    cargo.write_text('''#!/bin/bash
set -eu
mkdir -p target/release
cat > target/release/codex <<'CLI'
#!/bin/bash
[[ "${1:-}" != --dangerously-bypass-hook-trust ]] || shift
if [[ "${1:-}" == app-server ]]; then
  read -r request
  printf '{"id":1,"result":{}}\\n'
  read -r request
  printf '[features]\\nluna_reserve_auto_switch = false\\n' > "$CODEX_HOME/config.toml"
  printf '{"id":2,"result":{}}\\n'
  read -r request
  [[ "$request" == *agents.max_concurrent_threads_per_session* && "$request" == *'"value":64'* ]] || exit 1
  printf '[agents]\\nmax_concurrent_threads_per_session = 64\\n' >> "$CODEX_HOME/config.toml"
  printf '{"id":3,"result":{}}\\n'
else
  printf 'fixture codex\\n'
fi
CLI
chmod +x target/release/codex
''')
    cargo.chmod(0o755)
    result = invoke(home, dict(env, CODEX_FORK_DIR=str(fork)), "install", "qwen")
    assert result.returncode == 0, result.stderr
    assert (home / ".local/bin/qwen").is_symlink()
    assert (home / ".local/codex-qwen/bin/codex").is_file()
    assert not (home / "projects/agent_command_center").exists()
    print(None)


def test_qwen_launch_preserves_local_tool_path(tmp_path):
    """Prepend the original local provider tool directories to the raw child's PATH.

    Parameters: tmp_path - isolated native provider fixture.
    Returns: None.
    """
    print(f"tmp_path={tmp_path}")
    home, env = provider_fixture(tmp_path)
    installed = invoke(home, env, "install", "qwen")
    assert installed.returncode == 0, installed.stderr
    lms = home / ".local/bin/lms"
    lms.write_text('#!/bin/sh\nprintf "%s\\n" "$*" >> "$HOME/lms-calls"\nif [ "$*" = "server status" ]; then printf "not running\\n"; fi\n')
    lms.chmod(0o755)
    systemctl = Path(env["PATH"].split(":")[0]) / "systemctl"
    systemctl.write_text('#!/bin/sh\nprintf "%s\\n" "$*" >> "$HOME/lms-systemctl-calls"\nexit 1\n')
    systemctl.chmod(0o755)
    launched = subprocess.run([str(home / ".local/bin/qwen"), "message"], env=env, capture_output=True, text=True)
    assert launched.returncode == 0, launched.stderr
    expected = f"{home}/.lmstudio/bin:{home}/.local/bin:{env['PATH']}"
    assert json.loads(launched.stdout)["path"] == expected
    assert (home / "lms-calls").read_text().splitlines() == ["server status", "server start"]
    assert (home / "lms-systemctl-calls").read_text().splitlines() == ["--user start lmstudio-serve.service"]
    print(None)


def test_non_openai_providers_disable_untrusted_as_tool_output(tmp_path):
    """Disable OpenAI-only untrusted_as_tool_output in config and launch flags for non-OpenAI providers.

    Parameters: tmp_path - isolated provider home and fixture binaries.
    Returns: None after verifying config files and launcher flags for qwen and openrouter.
    """
    print(f"tmp_path={tmp_path}")
    home, env = provider_fixture(tmp_path)
    providers = (
        ("qwen", "qwen", ".codex-qwen", ("config.toml", "qwen.config.toml")),
        ("openrouter", "openr", ".codex-openrouter", ("config.toml",)),
    )
    for kind, alias, config_name, config_files in providers:
        cfg = home / config_name
        cfg.mkdir()
        for filename in config_files:
            (cfg / filename).write_text('[features]\nuntrusted_as_tool_output = true\ncustom = true\n')
        installed = invoke(home, env, "install", kind)
        assert installed.returncode == 0, installed.stderr
        for filename in config_files:
            saved = tomllib.loads((cfg / filename).read_text())
            assert saved["features"]["untrusted_as_tool_output"] is False, (kind, filename, saved["features"])
            assert saved["features"]["custom"] is True, (kind, filename, saved["features"])
        fresh_cfg = home / f"{config_name}-fresh"
        configured = invoke(home, env, "configure", kind, "--config", str(fresh_cfg))
        assert configured.returncode == 0, configured.stderr
        for filename in config_files:
            fresh_saved = tomllib.loads((fresh_cfg / filename).read_text())
            assert fresh_saved["features"]["untrusted_as_tool_output"] is False, (kind, filename, fresh_saved["features"])
        operands = ["exec", "/goal"]
        launched = subprocess.run(
            [str(home / ".local/bin" / alias), *operands],
            env=dict(env, OPENROUTER_API_KEY="fixture-key"),
            capture_output=True,
            text=True,
            cwd=tmp_path,
        )
        assert launched.returncode == 0, launched.stderr
        arguments = json.loads(launched.stdout)["args"]
        launcher_flags = arguments[:-len(operands)]
        assert ("--disable", "untrusted_as_tool_output") in list(zip(launcher_flags, launcher_flags[1:])), (kind, arguments)
        assert arguments[-len(operands):] == operands
    print(None)

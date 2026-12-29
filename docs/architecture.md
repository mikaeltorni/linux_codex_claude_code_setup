# Installer architecture

This page shows how the public installer entrypoints route work into the shell and Rust setup tools, and where this repository hands off to other projects or vendors.

```mermaid
flowchart TD
  User[User] --> Full[bash install.sh]
  Full -->|--barebones| Bootstrap[scripts/bootstrap_native.sh]
  Bootstrap --> Bare[Native setup-install]
  Full -->|other installer options| Framework[Shared installer framework]
  Framework --> Manifest[installer/components.sh]
  Manifest --> Plan[Validate and plan selection]
  Bare --> Plan
  Plan -->|accepted install| Preflight[Build native Rust tools]
  Preflight --> Shell[Selected shell component functions in lib/]
  Preflight --> Native[Native commands in src/bin/]
  Shell --> Native
  Shell --> Fork[Codex fork installer]

  Defaults[default.json] --> Prompt[Prompt and marketplace tools]
  Native --> Prompt
  Native --> Vendor[Vendor lifecycle and configuration]
  Vendor --> Claude[Claude Code]
  Vendor --> Cline[Cline]
  Vendor --> Grok[Grok]
  Vendor --> OpenCode[opencode]
  Vendor --> Vibe[Mistral Vibe]
  Vendor --> Antigravity[Google Antigravity]
  Prompt --> PromptsRepo[programming_prompts checkout]
  Fork --> CodexRepo[Codex fork checkout and build]
  Shell --> Providers[Qwen and OpenRouter helpers]
  Shell --> Extras[Accounts, history sync, hook trust, autoupdate]

  ACC[Agent Command Center] -. may install tracking-aware Codex wrapper .-> Full
  Status[linux_coding_agents_status_bar] -. owns delegated Claude display .-> Claude
```
## Ownership and boundaries

- `install.sh` is the public full installer entrypoint. It loads the shared installer framework and this repository's component manifest. The framework handles selection and lifecycle routing; component implementations live in this repository.
- `--barebones` branches to `scripts/bootstrap_native.sh` before loading the full framework. The native `setup-install` command provides standalone component selection and installation.
- `installer/components.sh` declares CLI, configuration, and prompt component IDs. `lib/` contains shell integration and component operations. Rust binaries under `src/bin/` own native vendor lifecycles, provider operations, prompt setup, marketplace generation, accounts, and related setup commands.
- `default.json` defines the prompt defaults. Generated component metadata in `installer/` is checksum-bound to it. Prompt and plugin content is owned by the external `programming_prompts` repository.
- The default Codex source is the `mikaeltorni/codex` fork; `--codex-source npm` selects the npm distribution. The installer does not own Codex product behavior.
- Agent Command Center may install the tracking-aware Codex wrapper and owns tracker behavior. `linux_coding_agents_status_bar` owns delegated Claude display configuration.
- Vendor authentication remains with each vendor's CLI. In particular, opencode authentication uses `opencode auth login`; the installer manages its binary and selected defaults.

For user-facing install commands and settings, see the [README](../README.md).

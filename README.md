<p align="center">
  <img src="logo/tete-serpent.png" alt="Harsnake" width="180">
</p>

<h1 align="center">Harsnake</h1>

<p align="center">
  A lightweight, headless coding agent harness in Rust — CLI and ACP first.
</p>

<p align="center">
  <a href="https://github.com/GregoireLoens/harsnake/actions/workflows/ci.yml"><img src="https://github.com/GregoireLoens/harsnake/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/GregoireLoens/harsnake/releases"><img src="https://img.shields.io/github/v/release/GregoireLoens/harsnake" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License"></a>
  <a href="https://agentclientprotocol.com/"><img src="https://img.shields.io/badge/ACP-v1-6f42c1.svg" alt="ACP v1"></a>
</p>

Harsnake runs one prompt to completion, auto-approves tool calls, streams progress, and exposes both a non-interactive CLI and an **Agent Client Protocol v1** server for Paseo.

## Features

- **CLI** — `harsnake run`, `models`, `skills`, `self-update`, `acp`
- **ACP v1 over stdio** — sessions, updates, model/thinking options, cancellation, skills
- **Auto-approval** — native and MCP tools execute without permission prompts
- **Autonomous loop** — retries, tool-error recovery, truncation continuation, no default turn cap
- **Providers** — OpenAI-compatible (OpenAI, OpenCode Go, llama.cpp/Ollama, OpenRouter) and Anthropic
- **Native tools** — `read_file`, `write_file`, `edit_file`, `bash`, `glob`, `grep`
- **MCP** — stdio and Streamable HTTP, tool namespacing, per-session servers
- **Agent Skills** — `.agents/skills` and `~/.agents/skills`, progressive disclosure, `skill` tool, `/skill:<name>`
- **Compaction** — Pi defaults (`reserve 16 384`, `keep recent 20 000`)
- **Paseo provider** — optional ACP registration with the Paseo HTTP MCP server

## Install

Linux x86_64 is the primary 1.1 target. macOS x86_64/aarch64 builds are produced by the release matrix when available.

### One-line installer

```bash
curl -fsSL https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh | sh
```

With optional Paseo provider registration:

```bash
curl -fsSL https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh | sh -s -- --paseo
```

The installer verifies the SHA-256 checksum, installs `harsnake` to `~/.local/bin`, creates `~/.config/harsnake/config.toml` if missing, and writes `~/.local/share/harsnake/install.json`. It never uses `sudo`. `--paseo` only updates `~/.paseo/config.json` (with a backup) and runs `paseo reload`.

### Manual install

```bash
# Download the latest release tarball and SHA256SUMS from GitHub Releases
sha256sum -c SHA256SUMS
tar -xzf harsnake-v1.1.0-x86_64-unknown-linux-gnu.tar.gz
install -m 755 harsnake ~/.local/bin/harsnake
mkdir -p ~/.config/harsnake
cp harsnake.toml.example ~/.config/harsnake/config.toml
```

## Quick start

```bash
# 1. Configure a provider
export OPENCODE_GO_API_KEY=...
# or OPENAI_API_KEY / ANTHROPIC_API_KEY

# 2. Check the catalog
harsnake models

# 3. Run a task
harsnake run "Add a test for parse_config and make cargo test pass" \
  --model deepseek-v4.1-flash --thinking high --cwd ~/project

# 4. Machine-readable events
harsnake run --output ndjson "Fix the failing test"
```

Harsnake reads `AGENTS.md` from the workspace root and auto-approves every tool call. See [Security](#security) before using it on an untrusted repository.

## Paseo

Register Harsnake as an ACP provider on demand:

```bash
sh scripts/install.sh --paseo
```

Or add it manually to `~/.paseo/config.json`:

```json
{
  "agents": {
    "providers": {
      "harsnake": {
        "extends": "acp",
        "label": "Harsnake",
        "command": ["/home/me/.local/bin/harsnake", "acp"],
        "env": {
          "HARSNAKE_CONFIG": "/home/me/.config/harsnake/config.toml"
        },
        "enabled": true
      }
    }
  }
}
```

Then run `paseo reload`. The installer keeps a timestamped backup of `config.json` before editing it, and never touches Paseo's global plugin setting.

Paseo prerequisites:

- keep `harsnake` on `PATH` for the daemon;
- export the provider API key in the environment that starts Paseo.

## Update

```bash
harsnake self-update --check
harsnake self-update --check --json
harsnake self-update
harsnake self-update --rollback
```

Updates use the **stable** channel only. Harsnake verifies HTTPS, the release SHA-256 checksum, and installs atomically; the previous binary is kept as `harsnake.old` for rollback. Config, skills, and project files are never touched.

## Configuration

Harsnake reads:

1. `$HARSNAKE_CONFIG` if set;
2. `./harsnake.toml` (project);
3. `~/.config/harsnake/config.toml` (user).

Project values override user values. Start from [harsnake.toml.example](harsnake.toml.example):

```toml
default_model = "deepseek-v4.1-flash"
default_thinking = "medium"
max_turn_requests = 0        # 0 = unlimited (Pi standard)

[providers.opencode-go]
kind = "openai"
base_url = "https://opencode.ai/inference/go/openai/v1"
api_key_env = "OPENCODE_GO_API_KEY"
```

The example also includes OpenAI, a local llama.cpp endpoint, Anthropic, compaction, Agent Skills, and opt-in MCP recipes.

## CLI

| Command | Purpose |
|---|---|
| `harsnake run [PROMPT]` | Run one prompt to completion |
| `harsnake models [--json]` | List configured models |
| `harsnake skills [--json]` | List discovered Agent Skills |
| `harsnake self-update [options]` | Check/update/rollback the binary |
| `harsnake acp` | Run the ACP v1 server on stdio |

Useful `run` flags: `--model`, `--thinking`, `--cwd`, `--output text|ndjson`, `--max-turn-requests`, `--timeout`, `--skill`, `--no-skills`, `--no-instructions`, `--quiet`.

Exit codes: `0` completed, `1` incomplete/error, `2` usage/skill error, `3` config/auth, `10` update available (`self-update --check`), `130` cancelled.

## ACP

```bash
harsnake acp
```

ACP is JSON-RPC over stdin/stdout; logs go to stderr. Harsnake implements `initialize`, `session/new`, `session/prompt`, `session/cancel`, `session/set_config_option`, and `session/update`, including `available_commands_update` for skills. `session/load` is intentionally unsupported in 1.0/1.1.

The provider is tested end-to-end with Paseo, including its injected HTTP MCP server. See [docs/e2e-paseo.md](docs/e2e-paseo.md).

## Skills

A skill is an Agent Skills directory:

```text
my-skill/
├── SKILL.md
├── references/
└── scripts/
```

```markdown
---
name: my-skill
description: What it does and when to use it.
---
Instructions for the model.
```

Discovery is **only** via:

- project `.agents/skills/` (from the workspace up to the git root);
- user `~/.agents/skills/`.

Extra locations can be added in `[skills].paths`. Only metadata is loaded at startup; the body is loaded by the `skill` tool or `/skill:<name>`. Skill directories are read-only to file tools by default.

## MCP

MCP is opt-in; no server is active by default. Configure stdio or Streamable HTTP servers:

```toml
[mcp.context7]
transport = "stdio"
command = "npx"
args = ["-y", "@upstash/context7-mcp"]
enabled = true
```

Paseo injects its own MCP server per session; that injection is automatic and does not require configuration.

## Architecture

Harsnake is a single Rust binary with a shared agent core:

```text
CLI / ACP -> turn loop -> providers
                    -> native tools + MCP + skills
                    -> compaction
                    -> event sink (stdout / ACP updates)
```

Release binary: ~6 MiB stripped. Startup `harsnake --version`: ~0.7 ms p50. Idle ACP RSS: ~6.6 MiB on the reference Linux machine. See [docs/implementation.md](docs/implementation.md).

## Security

Harsnake executes every tool without asking for approval, including `bash` and MCP tools. It has the same permissions as the user running it. Use it in a trusted workspace, ideally a container or disposable worktree. Filesystem tools are confined to the workspace and read-only skill roots, but shell commands are not sandboxed.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `harsnake: command not found` | Add `~/.local/bin` to `PATH` or rerun the installer with `--dir` |
| `HTTP 401` / `403` | Export the provider key in the environment that starts the CLI/Paseo |
| `no configuration found` | Copy `harsnake.toml.example` to `~/.config/harsnake/config.toml` |
| Paseo provider missing | Run `sh scripts/install.sh --paseo` or add `agents.providers.harsnake` manually, then `paseo reload` |
| `self-update` checksum error | Re-download from GitHub Releases; the current binary is untouched |
| Context overflow | Increase the model context or tune `[compaction]` |

More diagnostics: `harsnake models`, `harsnake skills`, `paseo status`, and `HARSNAKE_LOG=debug harsnake run ...`.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
./scripts/test.sh
./scripts/check-readme.sh
```

The test suite covers CLI, ACP, OpenAI/Anthropic adapters, MCP stdio/HTTP, skills, config, update, compaction, model/thinking options, and cancellation.

## Docs

- [Harsnake 1.0 specification](docs/specs/harsnake-1.0.md)
- [Harsnake 1.1 specification](docs/specs/harsnake-1.1.md)
- [Harsnake 1.3 specification (draft)](docs/specs/harsnake-1.3.md)
- [Implementation map](docs/implementation.md)
- [Paseo E2E checklist](docs/e2e-paseo.md)

## License

MIT. See [LICENSE](LICENSE).

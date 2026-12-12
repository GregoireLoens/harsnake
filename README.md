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

Harsnake 1.3 adds provider connections with model discovery, real per-model thinking levels, and subagents with isolated contexts and git worktrees.

## Features

- **Provider connections** — OpenAI, OpenRouter, OpenCode Go, DeepSeek, Mistral, and local OpenAI-compatible endpoints.
- **Four API dialects** — `openai-completions`, `openai-responses`, `anthropic-messages`, `google-generative-ai`.
- **Auth modes** — stored API key, environment variable, secret command, custom headers, local no-auth, and OAuth (OpenAI/ChatGPT and OpenRouter).
- **Model discovery** — every model exposed by the provider, discovered on demand, merged with a built-in catalog and explicit overrides, cached in `~/.cache/harsnake/models.json`.
- **Real thinking levels** — `off`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max`, with per-model provider mappings, budgets, adaptive Anthropic thinking, reasoning-item replay, and ACP `thought_level`.
- **Subagents** — blocking or background `spawn_agent`, profiles, isolated context, own model/thinking, read-only mode, cancellation, timeouts, parallel worktrees, and direct `agent_apply`.
- **CLI** — `run`, `providers`, `auth`, `models`, `agents`, `skills`, `config migrate`, `self-update`, `acp`.
- **ACP v1 over stdio** — sessions, updates, grouped model options, dynamic thinking options, subagent tool calls, cancellation, skills.
- **Native tools** — `read_file`, `write_file`, `edit_file`, `bash`, `glob`, `grep`.
- **MCP** — stdio and Streamable HTTP, tool namespacing, per-session servers.
- **Agent Skills** — `.agents/skills` and `~/.agents/skills`, progressive disclosure, `skill` tool, `/skill:<name>`.
- **Compaction** — Pi defaults (`reserve 16 384`, `keep recent 20 000`), configurable thinking.

## Install

Linux x86_64 is the current release target. macOS x86_64/aarch64 builds are produced by the release matrix when available.

### One-line installer

```bash
curl -fsSL https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh | sh
```

With optional Paseo provider registration:

```bash
curl -fsSL https://raw.githubusercontent.com/GregoireLoens/harsnake/main/scripts/install.sh | sh -s -- --paseo
```

The installer verifies the SHA-256 checksum, installs `harsnake` to `~/.local/bin`, creates `~/.config/harsnake/config.toml` if missing, and writes `~/.local/share/harsnake/install.json`. It never uses `sudo`. `--paseo` only adds the regular ACP provider entry to `~/.paseo/config.json` (with a backup) and runs `paseo reload`.

### Manual install

```bash
sha256sum -c SHA256SUMS
tar -xzf harsnake-v1.3.0-x86_64-unknown-linux-gnu.tar.gz
install -m 755 harsnake ~/.local/bin/harsnake
mkdir -p ~/.config/harsnake
cp harsnake.toml.example ~/.config/harsnake/config.toml
harsnake --version
```

## Quick start

```bash
# 1. See built-in and configured providers
harsnake providers list

# 2. Store a provider credential (or export the provider's env var)
harsnake auth login opencode-go --mode api-key

# 3. Discover every model available to that credential
harsnake models --provider opencode-go --refresh

# 4. Run a task
harsnake run "Add a test for parse_config and make cargo test pass" \
  --model opencode-go/deepseek-v4.1-flash --thinking high --cwd ~/project

# 5. Machine-readable events
harsnake run --output ndjson "Fix the failing test"
```

Harsnake reads `AGENTS.md` from the workspace root and auto-approves every tool call. See [Security](#security) before using it on an untrusted repository.

## Providers and models

A provider declares its API, base URL, auth mode, and model source:

```toml
[providers.opencode-go]
name = "OpenCode Go"
api = "openai-completions"
base_url = "https://opencode.ai/inference/go/openai/v1"
auth = "api_key"
api_key_env = "OPENCODE_GO_API_KEY"
models = "dynamic"

[providers.local]
api = "openai-completions"
base_url = "http://127.0.0.1:8080/v1"
auth = "none"
models = "dynamic"
```

- `models = "dynamic"` discovers models from the provider, then falls back to the built-in catalog and cache.
- `models = "builtin"` uses only the built-in catalog.
- `models = "explicit"` uses only `[[models]]` entries.

The public model identifier is `provider/model`:

```bash
harsnake run "..." --model opencode-go/deepseek-v4.1-flash
```

A short alias such as `deepseek-v4.1-flash` is accepted only when it is unique.

Model discovery uses `GET /models` (OpenAI, OpenCode Go, DeepSeek, Mistral, local), `GET /models/user` (OpenRouter), or a custom `models_url`. Discovery is never required at startup: the cache is used offline, and `harsnake models --refresh` performs network I/O explicitly.

```bash
harsnake models
harsnake models --provider openrouter --json
harsnake models --refresh
```

### Auth

| Mode | Configuration |
|---|---|
| Stored API key | `harsnake auth login <provider> --mode api-key` (`auth.json`, mode 0600) |
| Environment | `api_key_env = "PROVIDER_API_KEY"` (or `auth_env`) |
| Secret command | `api_key_command = "!secret-tool read provider"` |
| Custom headers | `[providers.x.headers]` with literals, `$ENV`, or `!command` |
| Local | `auth = "none"` |
| OAuth | `harsnake auth login <provider> --mode oauth` |

OAuth uses PKCE with a loopback callback, a device flow when the provider requires it, and automatic refresh. The headless flow supports pasting the full callback URL back into the terminal.

`harsnake auth status --json` reports the mode, source, account label, and expiry without revealing secrets. OAuth tokens and API keys are never written to logs or transcripts.

## Thinking

Each model exposes its exact levels. A level that is not listed is rejected:

```bash
harsnake run "..." --model openai/gpt-6.2-sol --thinking xhigh
```

Rich thinking metadata uses an inline TOML table:

```toml
[[models]]
id = "openai/gpt-6.2-sol"
provider = "openai"
model = "gpt-6.2-sol"
context_window = 400000
max_output_tokens = 128000
thinking = { levels = ["off", "minimal", "low", "medium", "high", "xhigh", "max"], default = "medium", format = "openai-responses", provider_values = { xhigh = "xhigh", max = "max" } }
```

Provider mappings:

- **OpenAI Chat Completions** — `reasoning_effort`.
- **OpenAI Responses** — `reasoning.effort`; reasoning items and encrypted content are replayed across turns.
- **Anthropic** — adaptive thinking (`thinking.type = adaptive`, `output_config.effort`) or signed thinking budgets; signatures are preserved.
- **Google Gemini** — `thinkingLevel` or `thinkingBudget`.
- **OpenRouter** — `reasoning.effort`; `xhigh`/`max` only when mapped.
- **Local OpenAI-compatible** — `enable_thinking`, `chat_template_kwargs`, `thinking_budget`, or `thinking.type`.

For a model that always reasons, `off` is hidden and `--thinking off` is rejected. A model without reasoning exposes only `off`.

## Subagents

Subagents run with a fresh context, their own model/thinking, and a restricted tool set:

```toml
[agents.explore]
description = "Explore a codebase without writing"
tools = ["read_file", "glob", "grep"]
thinking = "low"
max_turn_requests = 40
max_duration_secs = 600
allow_subagents = false
read_only = true
```

Built-in profiles: `general`, `explore`, and `review`. Project profiles override them.

The model calls `spawn_agent` with `description`, `prompt`, `agent`, optional `model`/`thinking`, `isolation` (`shared`, `read_only`, `worktree`), `background`, `apply`, and `context_files`.

- Blocking spawns wait for the child result.
- `background = true` returns an `agent_*` id immediately; use `agent_status`, `agent_wait`, `agent_cancel`, `agent_send`, and `agent_list`.
- A background child that writes defaults to a dedicated git worktree on `harsnake/subagent-<id>`.
- `agent_apply(id)` applies the diff directly into the parent working tree, never creates a commit, and is atomic on conflict.
- `spawn_agent(..., apply = true)` applies automatically on success.
- At the end of a turn, the parent waits for active children; `--cancel-children` cancels them instead.
- Limits: 4 active children per session, 8 spawns per turn, depth 2.

```bash
harsnake agents list
harsnake agents list --json
harsnake run --agent explore "Map the authentication flow"
```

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

Then run `paseo reload`. Paseo lists every available model grouped by provider and exposes the real thinking levels of the selected model. Subagents appear as regular tool calls. The installer keeps a timestamped backup of `config.json` and never touches Paseo's global plugin setting.

Paseo prerequisites:

- keep `harsnake` on `PATH` for the daemon;
- export the provider API key in the environment that starts Paseo, or store it with `harsnake auth login`.

## Update

```bash
harsnake self-update --check
harsnake self-update --check --json
harsnake self-update
harsnake self-update --rollback
```

Updates use the **stable** channel only. Harsnake verifies HTTPS, the release SHA-256 checksum, and installs atomically; the previous binary is kept as `harsnake.old` for rollback. Config, skills, credentials, and project files are never touched.

## Configuration

Harsnake reads, in order:

1. `$HARSNAKE_CONFIG` if set;
2. `./harsnake.toml` (project);
3. `~/.config/harsnake/config.toml` (user).

Project values override user values. Start from [harsnake.toml.example](harsnake.toml.example).

Existing 1.1 configurations remain valid. To convert legacy `kind` providers explicitly:

```bash
harsnake config migrate --to 3
```

Credentials live in `~/.config/harsnake/auth.json` (mode 0600), never in `harsnake.toml`. A provider without a valid credential remains configured and visible, but its models are marked unavailable by `harsnake models --json`.

## CLI

| Command | Purpose |
|---|---|
| `harsnake run [PROMPT]` | Run one prompt to completion |
| `harsnake providers list` | List built-in and configured providers |
| `harsnake providers add <id>` | Add a provider to the config |
| `harsnake providers remove <id> --yes` | Remove a provider and its stored credential |
| `harsnake auth login <provider>` | Store an API key or run OAuth |
| `harsnake auth status [--json]` | Show credential status without secrets |
| `harsnake auth logout <provider>` | Remove a stored credential |
| `harsnake models [--provider <id>] [--refresh] [--json]` | List or discover models |
| `harsnake agents list [--json]` | List agent profiles |
| `harsnake config migrate --to 3` | Migrate 1.1 providers to `api` |
| `harsnake skills [--json]` | List discovered Agent Skills |
| `harsnake self-update [options]` | Check/update/rollback the binary |
| `harsnake acp` | Run the ACP v1 server on stdio |

Useful `run` flags: `--model`, `--thinking`, `--agent`, `--api-key`, `--cwd`, `--output text|ndjson`, `--max-turn-requests`, `--timeout`, `--cancel-children`, `--skill`, `--no-skills`, `--no-instructions`, `--quiet`.

Exit codes: `0` completed, `1` incomplete/error, `2` usage/skill error, `3` config/auth, `10` update available (`self-update --check`), `130` cancelled.

## ACP

```bash
harsnake acp
```

ACP is JSON-RPC over stdin/stdout; logs go to stderr. Harsnake implements `initialize`, `session/new`, `session/prompt`, `session/cancel`, `session/set_config_option`, and `session/update`, including `available_commands_update` for skills.

`session/new` returns `configOptions` with every model grouped by provider. `thought_level` contains only the levels supported by the current model; changing the model recomputes the list. There is no artificial model cap. `session/load` is intentionally unsupported.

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

Paseo injects its own MCP server per session; that injection is automatic and does not require configuration. MCP tools are filtered by the active agent profile.

## Architecture

Harsnake is a single Rust binary with a shared agent core:

```text
CLI / ACP -> turn loop -> provider catalog + discovery + auth
                    -> profiles + subagents + worktrees
                    -> native tools + MCP + skills
                    -> thinking + compaction
                    -> event sink (stdout / ACP updates)
```

Release binary: ~7 MiB stripped. Startup `harsnake --version`: under 1 ms p50. See [docs/implementation.md](docs/implementation.md).

## Security

Harsnake executes every tool without asking for approval, including `bash` and MCP tools. It has the same permissions as the user running it. Use it in a trusted workspace, ideally a container or disposable worktree. Filesystem tools are confined to the workspace and read-only skill roots, but shell commands are not sandboxed. `agent_apply` applies a worktree diff atomically and refuses unfinished children.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `harsnake: command not found` | Add `~/.local/bin` to `PATH` or rerun the installer with `--dir` |
| `has no API key` | Run `harsnake auth login <provider>` or export its env var |
| OAuth token expired | Run `harsnake auth login <provider> --mode oauth` again |
| `no configuration found` | Copy `harsnake.toml.example` to `~/.config/harsnake/config.toml` |
| `unknown model` / alias collision | Use the canonical `provider/model` id from `harsnake models` |
| Thinking level rejected | Use one of the model's listed levels; `xhigh`/`max` need a provider mapping |
| `maximum 4 active subagents` | Wait, cancel, or apply a child before spawning another |
| Worktree apply conflict | Resolve the parent changes, then retry `agent_apply` |
| Paseo provider missing | Run `sh scripts/install.sh --paseo` or add `agents.providers.harsnake` manually, then `paseo reload` |
| `self-update` checksum error | Re-download from GitHub Releases; the current binary is untouched |
| Context overflow | Increase the model context or tune `[compaction]` |

More diagnostics: `harsnake models --json`, `harsnake auth status --json`, `harsnake skills`, `paseo status`, and `HARSNAKE_LOG=debug harsnake run ...`.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
./scripts/test.sh
./scripts/check-readme.sh
```

The test suite covers CLI commands, ACP, providers and OAuth, model discovery and caching, all thinking mappings, subagents and worktrees, MCP stdio/HTTP, skills, config migration, update, compaction, and cancellation.

## Docs

- [Harsnake 1.0 specification](docs/specs/harsnake-1.0.md)
- [Harsnake 1.1 specification](docs/specs/harsnake-1.1.md)
- [Harsnake 1.3 specification](docs/specs/harsnake-1.3.md)
- [Implementation map](docs/implementation.md)
- [Paseo E2E checklist](docs/e2e-paseo.md)

## License

MIT. See [LICENSE](LICENSE).

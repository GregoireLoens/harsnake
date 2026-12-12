<p align="center">
  <img src="logo/tete-serpent.png" alt="Harsnake" width="180">
</p>

<h1 align="center">Harsnake</h1>

<p align="center">
  A lightweight, headless coding agent harness in Rust — CLI and ACP first.
</p>

Harsnake is a small autonomous coding agent for people who want the harness, not the UI. It runs one prompt to completion, auto-approves every tool call, streams progress, and exposes both a non-interactive CLI and an **Agent Client Protocol v1** server for Paseo.

## Features

- **CLI** — `harsnake run`, `harsnake models`, `harsnake skills`, `harsnake acp`
- **ACP v1 over stdio** — sessions, streaming updates, model/thinking config options, cancellation, skill commands
- **Auto-approval** — native tools and MCP tools execute without permission prompts
- **Autonomous loop** — retries, tool-error recovery, continuation on truncation, no default turn cap
- **OpenAI-compatible + Anthropic providers** — OpenAI, OpenCode Go, llama.cpp/Ollama, OpenRouter, Anthropic
- **Native tools** — `read_file`, `write_file`, `edit_file`, `bash`, `glob`, `grep`
- **MCP client** — stdio and Streamable HTTP, tool namespacing, per-session servers
- **Agent Skills** — `SKILL.md` discovery in `.agents/skills` and `~/.agents/skills`, progressive disclosure, `skill` tool, `/skill:<name>`
- **Compaction** — Pi defaults (`reserve 16 384`, `keep recent 20 000`) with optional ACP `compaction_update`
- **No GUI, no TUI, no REPL** — the terminal is for commands; Paseo (or another ACP client) is the interactive surface

## Build

```bash
cargo build --release
./target/release/harsnake --version
```

Linux x86_64 is the primary target; macOS is secondary. Windows is not supported in 1.0.

## Configure

```bash
cp harsnake.toml.example harsnake.toml
# or: mkdir -p ~/.config/harsnake && cp harsnake.toml.example ~/.config/harsnake/config.toml
```

Set the API key environment variable for the provider you use:

```bash
export OPENCODE_GO_API_KEY=...
# or OPENAI_API_KEY / ANTHROPIC_API_KEY
```

`harsnake models` lists the configured models. `AGENTS.md` at the workspace root is loaded into the system prompt.

## CLI

```bash
# One prompt, auto-approved tools, streamed text
harsnake run "Add a test for parse_config and make cargo test pass" \
  --model deepseek-v4.1-flash --thinking high --cwd ~/projet

# Machine-readable NDJSON events
harsnake run --output ndjson "Fix the failing test"

# Prompt from stdin
echo "Review this change" | harsnake run -

# Force a skill
harsnake run --skill pdf-tools "Extract the tables"

# List models and skills
harsnake models --json
harsnake skills --json
```

Exit codes: `0` completed, `1` incomplete/error, `2` usage/skill error, `3` config/auth, `130` cancelled.

## Paseo / ACP

Harsnake implements ACP v1:

```bash
harsnake acp
```

Register it as a custom ACP provider in Paseo (`~/.paseo/config.json`):

```json
{
  "agents": {
    "providers": {
      "harsnake": {
        "extends": "acp",
        "label": "Harsnake",
        "command": ["/absolute/path/to/harsnake", "acp"],
        "env": {
          "HARSNAKE_CONFIG": "/home/you/.config/harsnake/config.toml"
        },
        "enabled": true
      }
    }
  }
}
```

Paseo discovers models and thinking levels from ACP `configOptions`. Harsnake accepts Paseo's injected HTTP MCP server and exposes those tools to the model. Skills are advertised through `available_commands_update`; `/skill:<name>` also works as a plain prompt command.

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

- project `.agents/skills/` (from the workspace up to the git root)
- user `~/.agents/skills/`

Extra locations can be added in `[skills].paths`. Only `name` and `description` are loaded at startup; the full `SKILL.md` is loaded when the model calls the `skill` tool or when `/skill:<name>` is used. Skill directories are read-only to the file tools by default.

## MCP

MCP servers are **opt-in**; none is enabled by default. Configure stdio or HTTP servers:

```toml
[mcp.context7]
transport = "stdio"
command = "npx"
args = ["-y", "@upstash/context7-mcp"]
enabled = true
```

Paseo injects its own MCP server per session; no configuration is required for that.

## Security

Harsnake executes every tool without asking for approval, including `bash` and MCP tools. It has the same permissions as the user running it. Use it in a trusted workspace, ideally a container or a disposable worktree. Filesystem tools are confined to the workspace and read-only skill roots, but shell commands are not sandboxed.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

The test suite covers CLI, ACP, MCP (stdio + HTTP), skills, compaction, model/thinking options and cancellation. The 1.0 specification lives in [docs/specs/harsnake-1.0.md](docs/specs/harsnake-1.0.md), the 1.1 distribution/branding specification in [docs/specs/harsnake-1.1.md](docs/specs/harsnake-1.1.md), the implementation map in [docs/implementation.md](docs/implementation.md), and the Paseo checklist in [docs/e2e-paseo.md](docs/e2e-paseo.md).

## License

MIT

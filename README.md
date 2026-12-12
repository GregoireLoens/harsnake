# Harsnake

ACP-first personal coding harness built on OpenCode Core. No HTTP server, no TUI, no desktop: one process, ACP over stdio, SQLite sessions, OpenAI-compatible providers, and the client's terminal for shell commands.

> Status: MVP implemented. The design lives in [`specs/`](specs/). The OpenCode source analysis lives in [`docs/`](docs/).

## What works

- `harsnake acp` — ACP stdio server (`initialize`, `session/new`, `load`, `list`, `resume`, `prompt`, `cancel`, `close`, `delete`, `fork`, `set_mode`, `set_config_option`).
- Durable sessions on OpenCode Core/SQLite, including `session/load` replay and resume after a process restart.
- OpenAI-compatible providers (vLLM, Ollama, llama.cpp, LM Studio, DeepSeek, Qwen, GLM, OpenRouter, Together, Fireworks, Groq…).
- Image prompt blocks forwarded to vision-capable models; image reads work through `read`. Image generation is a phase 2 extension.
- `core.profile: "lean"` by default: watchers disabled, lean tool pruning, optional MCP/Code Mode; the Location graph replaces unused optional nodes (artifacts, generation, voice, web search, forms, RPC, worktrees, direct MCP tools); `full` restores the unpruned graph and tool registry.
- Lean direct tools (`read`, `write`, `edit`, `glob`, `grep`, `shell`, `subagent`, `skill`) with ACP permission requests. Skills are loaded from explicit config paths and from `<cwd>/.harsnake/skills/`.
- `shell` via the client's ACP terminal (`terminal/create` → `wait_for_exit` → `output` → `kill/release`), with a local `Bun`/Node fallback.
- MCP stdio/HTTP servers passed by ACP `session/new` or `session/load` or local `mcp.servers`, exposed lazily through `mcp.list` / `mcp.describe` / `mcp.call`, plus `resources`, `read_resource`, `prompts` and `prompt`; `mcp.allow` filters servers and tools.
- Opt-in `webfetch` via `tools.web.enabled`: bounded Core fetch with the `webfetch` permission; disabled by default.
- Opt-in Code Mode (`execute`) in Core full mode: `path`, `Bun.file`/`Bun.write`/`Bun.Glob`, persistent REPL across calls, and `timeout`/`background` inputs, with a filtered catalog (`read`, `write`, `edit`, `glob`, `grep`, `shell`, `mcp`); `codemode.agents` additionally enables `agent()`/`llm()` inside scripts. Disabled by default.
- Token usage and the Core context ledger exposed in `_meta["harsnake/usage"]` (totals, sections, buckets, budget, compaction state) and logged as `token.ledger`.
- Compaction and tool-output limits mapped from `context.compaction`, `context.toolOutputMax`, `tools.shell.*` and `tools.tool_output`.
- Project commands from `.harsnake/commands/*.md`, plus `/model`, `/agent`, `/compact` shortcuts and `available_commands_update`.
- Redacted logs, optional file logging with rotation, database/config permissions, external-directory checks, and destructive shell-command blocking.
- `harsnake doctor` and `harsnake debug <config|db|tokens>` diagnostics.
- Title heuristic on the first prompt: no title model call.

## Install

```bash
npm install
```

`npm install` also runs `scripts/patch-core.mjs`, which applies the small
`vendor/core-patch` change to `@opencode/core@2.5.1`. If you install with
`--ignore-scripts`, run `npm run patch:core` once.

Run from source:

```bash
npm run acp
# or
node bin/harsnake.mjs acp
```

Build/bundle later:

```bash
npm run build
```

## Configure

Harsnake reads, in order:

1. `HARSNAKE_CONFIG_CONTENT`
2. `HARSNAKE_CONFIG`
3. `<cwd>/.harsnake/config.jsonc`
4. `~/.config/harsnake/config.jsonc`

Minimal local provider:

```jsonc
{
  "model": "local/qwen",
  "providers": {
    "local": {
      "name": "Local",
      "package": "@opencode/ai/providers/openai-compatible",
      "settings": {
        "baseURL": "http://127.0.0.1:8000/v1",
        "provider": "local",
        "apiKey": "none"
      },
      "models": {
        "qwen": {
          "modelID": "Qwen/Qwen2.5-Coder-32B-Instruct",
          "name": "Qwen Coder",
          "capabilities": { "tools": true, "input": ["text"], "output": ["text"] },
          "limit": { "context": 32768, "output": 8192 },
          "cost": { "input": 0, "output": 0 }
        }
      }
    }
  }
}
```

See [`harsnake.example.jsonc`](harsnake.example.jsonc) for a cloud example.

Environment:

| Variable | Effect |
| --- | --- |
| `HARSNAKE_CONFIG` | config file |
| `HARSNAKE_CONFIG_CONTENT` | inline JSON/JSONC config |
| `HARSNAKE_DB` | SQLite path (default `$XDG_DATA_HOME/harsnake/harsnake.db`) |
| `HARSNAKE_HOME` | data home override |
| `HARSNAKE_MODEL` | `provider/model` override |
| `HARSNAKE_PROFILE` | `lean` (default) or `full` |
| `HARSNAKE_CODEMODE` | `1` enables full Code Mode (`0` disables) |
| `HARSNAKE_CODEMODE_AGENTS` | `1` enables `agent()`/`llm()` inside Code Mode |
| `HARSNAKE_WEB` | `1` enables the opt-in `webfetch` tool |
| `HARSNAKE_LOG_LEVEL` | `error`, `warn`, `info`, `debug`, `trace` |
| `HARSNAKE_LOG_FORMAT` | `text` or `json` |

## Paseo

Declare an ACP agent whose command is:

```bash
harsnake acp
```

Paseo 0.18.2 advertises `terminal: true` and `fs.*: false`; Harsnake therefore delegates shell commands to Paseo's terminal and keeps filesystem tools local. See [`specs/23-adr-001-paseo-capabilities.md`](specs/23-adr-001-paseo-capabilities.md).

## Test

```bash
npm test
npm run typecheck
```

The suite (44 tests) spawns real ACP child processes against a fake OpenAI-compatible provider and covers text streaming, image prompt blocks, tool calls + permissions with rejection, skills and auto-discovery, ACP terminal shell and local fallback, opt-in `webfetch`, lazy MCP stdio/HTTP/allowlist/config/resources/prompts, subagents, full Code Mode (path/Bun/REPL), Code Mode agents (`llm()`), core-lean graph replacements, session fork/list pagination/replay with tool calls, commands, model switching, crash recovery, backup/restore, security checks, token ledger, logger redaction, CLI diagnostics, and config merging. It also drives a real Paseo 0.18.2 daemon with Harsnake as a custom ACP provider (`initialize`, `session/new`, prompt, permissions, terminal); that test is skipped when Paseo 0.18.2 is not installed.

## Architecture

```text
Paseo / ACP client
  │ ACP stdio (NDJSON)
  ▼
src/main.ts
  ├─ src/acp/server.ts      ACP handlers, updates, permissions
  ├─ src/host.ts            CoreHost: ManagedRuntime over Core
  ├─ src/tools/shell.ts     ACP terminal shell (+ local fallback)
  ├─ src/config.ts          config + database path
  └─ OpenCode Core          Session, Bus, Tool, Permission, MCP, SQLite
       └─ vendor/core-patch  childReplacements for the lean Location graph
```

The `core-lean` profile is a real graph replacement, not only a tool filter:
`Artifact`, `Generate`, `Voice`, `UsageLimits`, `WebSearch`, `Reference`, `Form`,
`Rpc`, `WorktreeStrategies`, and `McpTool` are mocked with dependency-free layers
in every Location instance. The three-line Core patch is vendored under
[`vendor/core-patch`](vendor/core-patch/) and applied by `npm install`; see
[`scripts/vendor-core.mjs`](scripts/vendor-core.mjs) to regenerate it.

## MVP limitations

- The lean graph replaces optional Location nodes, but the `@opencode/core` npm package still ships their modules; a tree-shaken Core build is a v2 optimization, not an MVP behavior.
- `session/fork` is a Harsnake ACP extension (ACP v1 has no stable fork method); clients that do not call it are unaffected.
- MCP resources/prompts/OAuth are not exposed.
- One process per agent; multi-session sharing the same `cwd` shares a Core instance.

## Optional extensions (phase 2)

- `websearch` with a configured provider and the `network` permission;
- image/video generation providers and media storage (image input is already supported);
- a skills UI beyond the existing `skill` tool;
- physically tree-shaken `core-min` build.

These are specified as extensions in [`specs/22-skills-commandes-extensions.md`](specs/22-skills-commandes-extensions.md) and are disabled by default.

## License

Apache-2.0. See [`LICENSE`](LICENSE).

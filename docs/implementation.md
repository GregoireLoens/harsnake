# Harsnake 1.0 / 1.1 — implementation map

| Area | Code | Verification |
|---|---|---|
| CLI (`run`, `models`, `skills`, `acp`, version) | `src/main.rs` | `tests/cli.rs` |
| Config merge/validation, providers/models, compaction, skills, MCP | `src/config.rs` | `tests/config.rs`, CLI tests |
| OpenAI-compatible streaming/tools/thinking | `src/providers/openai.rs` | `tests/openai_provider.rs` |
| Anthropic messages/streaming/thinking | `src/providers/anthropic.rs` | `tests/anthropic_provider.rs` |
| Scripted mock provider | `src/providers/mock.rs` | all E2E tests |
| Agent loop, retries, tools, skills, compaction | `src/agent/mod.rs` | CLI/ACP tests |
| Native tools + path confinement + bash process groups | `src/tools/mod.rs` | CLI/ACP tests, MCP tests |
| MCP stdio + HTTP, namespacing, schemas | `src/mcp/mod.rs` | `tests/mcp.rs`, Paseo E2E |
| Agent Skills discovery/loading/metadata | `src/skills/mod.rs` | `tests/skills.rs`, CLI/ACP tests |
| ACP v1 server, sessions, config options, commands, cancellation | `src/acp/mod.rs` | `tests/acp.rs`, Paseo E2E |
| Installer + Paseo provider registration | `scripts/install.sh` | `tests/install.rs` |
| Release packaging | `scripts/release.sh` | release dry-run |
| Self-update, check JSON, rollback | `src/update.rs`, `src/main.rs` | `tests/update.rs` |

## Verification

`cargo test` runs 34 integration tests (CLI, ACP, OpenAI/Anthropic adapters, MCP stdio/HTTP, skills, config, install, update). `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` are clean. Release binary: ~6.0 MiB, startup ~0.7 ms p50, idle ACP RSS ~6.6 MiB.

Real-provider smoke (OpenCode Go, `deepseek-v4.1-flash`): a text prompt returned `OK`; a tool prompt created `/tmp/harsnake-real/hello-real.txt` with `real tool OK` through the `write_file` and `bash` tools. OpenCode Go requests include the required `x-opencode-session` header.

`scripts/install.sh --paseo` was run against a local release feed and registered the config provider in `~/.paseo/config.json`; `paseo_list_models` returned the four configured models from the installed 1.1 binary.

## Deliberate 1.0 choices

- ACP v1 is implemented directly over JSON-RPC stdio instead of pulling the full SDK; the protocol behavior is covered by ACP tests and Paseo.
- MCP is implemented directly over stdio and Streamable HTTP; Paseo's injected HTTP MCP server is supported and exercised.
- `session/load` remains unsupported in 1.0 (as specified). Paseo may show persistence capabilities, but Harsnake does not advertise `loadSession`.
- Paseo 0.18.2 does not advertise `session.compaction` to custom ACP providers, so compaction is silent in its UI while remaining active and logged.
- Anthropic is implemented as a Should/1.0.x provider; the acceptance targets are OpenAI, OpenCode Go and local llama.cpp.
- The Paseo custom-icon/plugin feature was cancelled for 1.1 (user decision). Paseo uses the regular `agents.providers.harsnake` ACP entry, optionally registered by `install.sh --paseo`.

## Paseo evidence

See [e2e-paseo.md](e2e-paseo.md).

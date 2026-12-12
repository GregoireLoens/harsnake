# Harsnake 1.3 — implementation map

| Area | Code | Verification |
|---|---|---|
| CLI (`run`, `providers`, `auth`, `models`, `agents`, `config migrate`, `skills`, `acp`) | `src/main.rs` | `tests/cli.rs`, `tests/providers_1_3.rs` |
| Config merge/validation, canonical ids, profiles, compaction | `src/config.rs` | `tests/config.rs`, `tests/providers_1_3.rs` |
| Built-in provider catalog, discovery cache, discovered-model parsing | `src/catalog.rs` | `tests/providers_1_3.rs` |
| API keys, commands, headers, OAuth PKCE/device/refresh | `src/auth.rs` | `tests/providers_1_3.rs`, `src/auth.rs` unit test |
| OpenAI Chat Completions + local thinking formats | `src/providers/openai.rs` | `tests/openai_provider.rs`, `tests/thinking_1_3.rs` |
| OpenAI Responses + reasoning item replay | `src/providers/openai_responses.rs` | `tests/thinking_1_3.rs` |
| Anthropic adaptive/budget thinking + signatures | `src/providers/anthropic.rs` | `tests/anthropic_provider.rs`, `tests/thinking_1_3.rs` |
| Google Gemini streaming + thinking levels | `src/providers/google.rs` | `tests/thinking_1_3.rs` |
| Scripted mock provider with prompt routing | `src/providers/mock.rs` | all E2E tests, subagent tests |
| Agent loop, retries, thinking, skills, compaction | `src/agent/mod.rs` | CLI/ACP tests |
| Subagent profiles, lifecycle, limits, usage, worktrees | `src/subagent.rs`, `src/worktree.rs` | `tests/subagents_1_3.rs` |
| Native tools + profile filtering + path confinement | `src/tools/mod.rs` | CLI/ACP tests, subagent tests |
| MCP stdio + HTTP, namespacing, schemas | `src/mcp/mod.rs` | `tests/mcp.rs`, Paseo E2E |
| Agent Skills discovery/loading/metadata | `src/skills/mod.rs` | `tests/skills.rs`, CLI/ACP tests |
| ACP v1 server, grouped models, dynamic thought levels, subagent calls | `src/acp/mod.rs` | `tests/acp.rs`, Paseo E2E |
| Installer + Paseo provider registration | `scripts/install.sh` | `tests/install.rs` |
| Release packaging | `scripts/release.sh` | release dry-run |
| Self-update, check JSON, rollback | `src/update.rs`, `src/main.rs` | `tests/update.rs` |

## Verification

`cargo test` covers CLI commands, ACP, provider/model discovery and caching, auth precedence and OAuth device/refresh, all four API dialects, seven thinking levels and always-thinking models, reasoning/signature replay, subagents (blocking, background, read-only, depth, concurrency, cancellation, worktrees, direct apply), MCP, skills, config migration, install, and update.

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `./scripts/check-readme.sh` are clean. See the test counts and release evidence in the release notes.

## Notable 1.3 choices

- Provider configs are additive: legacy `kind = "openai"` maps to `api = "openai-completions"`, while `harsnake config migrate --to 3` writes the new form explicitly.
- Built-in model metadata is a fallback; provider discovery wins, explicit `[[models]]` overrides metadata without duplicating entries.
- Short model aliases are accepted only when unique; canonical ids are always `provider/model`.
- Auth precedence is runtime `--api-key` > `auth.json` > config key/command > environment.
- OAuth covers OpenAI/ChatGPT (PKCE loopback) and OpenRouter (PKCE + JSON token exchange), plus a generic device flow for providers that require it.
- The mock provider selects scenario steps by prompt, which allows parent/child/grandchild tests to share one deterministic scenario file.
- Subagent background children that write default to a dedicated git worktree; blocking children share the parent cwd unless `worktree` is requested.
- `agent_apply` is atomic: `git apply --check` runs before `git apply`; conflicts leave the parent and worktree untouched.
- Paseo uses a regular `agents.providers.harsnake` ACP entry; no plugin or custom icon is involved.

## Paseo evidence

See [e2e-paseo.md](e2e-paseo.md).

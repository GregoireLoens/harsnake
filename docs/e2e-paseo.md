# Paseo end-to-end checklist

Harsnake is exercised through Paseo as a custom ACP provider. The provider registration is:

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

After changing the config: `paseo reload`.

## Test setup

Use a temporary workspace and a mock provider config so no API key is needed:

```bash
mkdir -p /tmp/harsnake-paseo
cp harsnake.toml.example /tmp/harsnake-paseo/harsnake.toml
# replace providers/models with a mock provider and two models, or point
# HARSNAKE_CONFIG at a dedicated test config.
```

The mock scenario is selected with `HARSNAKE_MOCK_SCENARIO=/path/to/scenario.json`.
Paseo passes provider `env` to the ACP process.

## Golden flows

| Flow | Expected evidence |
|---|---|
| Discovery | Paseo lists provider `harsnake`, models from `configOptions`, thinking levels |
| Model selection | Agent runtime shows `model: mock-thinker` |
| Thinking selection | Agent runtime shows `thinking: high`; `agent_thought_chunk` appears in the timeline |
| Auto-approve | `write_file` then `bash cat` complete without permission requests; file exists |
| Autonomy | 3 LLM requests, 2 tool calls, one final answer, no user confirmation |
| MCP injection | Paseo's `paseo` HTTP MCP server is connected; ~70 tools are namespaced `mcp__paseo__*` |
| Skills | `/skill:demo` loads the skill instructions; command is advertised via `available_commands_update` |
| Compaction | Small context window forces a summarization request; the turn still ends `end_turn` |
| Cancellation | `sleep 60` tool is interrupted; agent returns to idle; no orphan process |

## Evidence from the 1.0 implementation run

- Agent `0c92b94…` (`harsnake/mock-thinker`, thinking `high`) wrote `/tmp/harsnake-paseo/paseo.txt` via `write_file`, then ran `cat paseo.txt` via `bash`; the recorded requests contain 70 `mcp__paseo__*` tools.
- Agent `a2e7b08…` received `/skill:demo do the skill test`; the recorded system prompt contained `HARSNAKE_SKILL_E2E` from `.agents/skills/demo/SKILL.md`.
- Agent `d905571…` ran with a deliberately small context window; the request log contains `purpose: chat`, `purpose: compaction`, `purpose: chat`.
- Agent `8018956…` was cancelled during `sleep 60`; no `sleep 60` process remained.
- Agent `40e3d26…` ran the same multi-tool flow with the **release** binary; the tool list contained 73 namespaced tools and `/tmp/harsnake-paseo/release-e2e.txt` was written.

## Notes

- Paseo 0.18.2 does not advertise `session.compaction` to custom ACP providers, so compaction is silent in the Paseo UI (it is logged and visible in the request/transcript evidence).
- Harsnake does not send `session/request_permission`; Paseo's Auto Accept toggle is therefore irrelevant but harmless.

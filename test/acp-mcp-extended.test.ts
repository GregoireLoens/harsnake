import { test } from "node:test"
import assert from "node:assert/strict"
import { fileURLToPath } from "node:url"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

const mcpFixture = fileURLToPath(new URL("./fixtures/mcp-echo.mjs", import.meta.url))

test("MCP gateway exposes resources and prompts", async () => {
  const provider = await fakeProvider((body) => {
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (results === 0) {
      return {
        body: toolStream("mcp_read_resource", "mcp", {
          action: "read_resource",
          server: "fake",
          uri: "echo://hello",
        }),
      }
    }
    if (results === 1) {
      return {
        body: toolStream("mcp_prompt", "mcp", {
          action: "prompt",
          server: "fake",
          prompt: "echo-prompt",
          arguments: {},
        }),
      }
    }
    return { body: textStream("mcp extended done") }
  })
  const harness = spawnHarness(providerConfig(provider.url))
  const { app, updates } = acpClient("mcp-extended-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "mcp-extended-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, {
        cwd: harness.dir,
        mcpServers: [{ type: "stdio", name: "fake", command: process.execPath, args: [mcpFixture], env: [] }],
      })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Use MCP resources and prompts" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    const output = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(output, /resource-hello/)
    assert.match(output, /prompt-hello/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

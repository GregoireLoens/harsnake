import { test } from "node:test"
import assert from "node:assert/strict"
import { fileURLToPath } from "node:url"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

const mcpFixture = fileURLToPath(new URL("./fixtures/mcp-echo.mjs", import.meta.url))

test("ACP exposes MCP lazily through mcp.list/describe/call", async () => {
  const names: string[] = []
  const provider = await fakeProvider((body) => {
    const tools = (body.tools ?? []).map((entry: any) => entry.function?.name).filter(Boolean)
    if (names.length === 0) names.push(...tools)
    const toolResults = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (toolResults === 0) {
      return { body: toolStream("mcp_list", "mcp", { action: "list" }) }
    }
    if (toolResults === 1) {
      return { body: toolStream("mcp_describe", "mcp", { action: "describe", server: "fake", tool: "echo" }) }
    }
    if (toolResults === 2) {
      return {
        body: toolStream("mcp_call", "mcp", {
          action: "call",
          server: "fake",
          tool: "echo",
          input: { text: "hello mcp" },
        }),
      }
    }
    return { body: textStream("MCP done") }
  })
  const harness = spawnHarness(providerConfig(provider.url), { logLevel: "debug" })
  const { app, updates } = acpClient("mcp-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "mcp-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, {
        cwd: harness.dir,
        mcpServers: [
          {
            type: "stdio",
            name: "fake",
            command: process.execPath,
            args: [mcpFixture],
            env: [],
          },
        ],
      })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Use the MCP gateway" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(names.includes("mcp"), `expected mcp gateway, got ${names.join(",")}`)
    assert.ok(!names.includes("echo"), `direct MCP tool should be hidden, got ${names.join(",")}`)
    const toolText = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(toolText, /echo:hello mcp/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

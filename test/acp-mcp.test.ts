import { test } from "node:test"
import assert from "node:assert/strict"
import { fileURLToPath } from "node:url"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

const mcpFixture = fileURLToPath(new URL("./fixtures/mcp-echo.mjs", import.meta.url))

test("ACP session/new installs an MCP stdio server and exposes its tool", async () => {
  let toolName = ""
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) return { body: textStream("MCP done") }
    const tool = (body.tools ?? []).find((entry: any) => String(entry.function?.name ?? "").includes("echo"))
    if (!tool) return { body: textStream("No echo tool") }
    toolName = tool.function.name
    return { body: toolStream("call_mcp", toolName, { text: "hello mcp" }) }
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
        prompt: [{ type: "text", text: "Call the echo MCP tool" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(toolName.includes("echo"), `expected an MCP echo tool, got ${toolName}`)
    const toolText = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(toolText, /echo:hello mcp/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

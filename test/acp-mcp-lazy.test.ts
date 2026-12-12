import { test } from "node:test"
import assert from "node:assert/strict"
import { existsSync } from "node:fs"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

const mcpFixture = fileURLToPath(new URL("./fixtures/mcp-echo.mjs", import.meta.url))

test("MCP servers stay lazy until the gateway is used", async () => {
  const marker = join("/tmp", `harsnake-mcp-marker-${process.pid}-${Date.now()}`)
  const provider = await fakeProvider((body) => {
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (results === 0) return { body: toolStream("mcp_lazy", "mcp", { action: "list" }) }
    return { body: textStream("mcp lazy done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      mcp: { allow: ["fake.echo"] },
    }),
  )
  const { app, updates } = acpClient("mcp-lazy-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "mcp-lazy-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, {
        cwd: harness.dir,
        mcpServers: [
          {
            type: "stdio",
            name: "fake",
            command: process.execPath,
            args: [mcpFixture],
            env: [{ name: "MCP_MARKER", value: marker }],
          },
        ],
      })
      assert.equal(existsSync(marker), false, "MCP server must not start during session/new")
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "List MCP tools" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.equal(existsSync(marker), true, "MCP server should start on first gateway use")
    const output = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(output, /echo/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

test("MCP allowlist hides unlisted servers and tools", async () => {
  const provider = await fakeProvider((body) => {
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (results === 0) return { body: toolStream("mcp_denied", "mcp", { action: "list" }) }
    return { body: textStream("mcp allow done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      mcp: { allow: ["other.echo"] },
    }),
  )
  const { app, updates } = acpClient("mcp-allow-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "mcp-allow-test", version: "0" },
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
        prompt: [{ type: "text", text: "List MCP tools" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    const output = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.doesNotMatch(output, /echo/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

test("MCP local config servers are usable without ACP mcpServers", async () => {
  const provider = await fakeProvider((body) => {
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (results === 0) return { body: toolStream("mcp_config", "mcp", { action: "list" }) }
    return { body: textStream("mcp config done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      mcp: {
        servers: {
          fake: { type: "stdio", command: process.execPath, args: [mcpFixture] },
        },
      },
    }),
  )
  const { app, updates } = acpClient("mcp-config-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "mcp-config-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "List MCP tools" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    const output = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(output, /echo/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

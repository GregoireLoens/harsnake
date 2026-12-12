import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, installFakeTerminal, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("ACP shell falls back to local execution when the client has no terminal", async () => {
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) return { body: textStream("local shell done") }
    return { body: toolStream("call_shell_local", "shell", { command: "printf 'local-shell'" }) }
  })
  const harness = spawnHarness(providerConfig(provider.url, {
    permissions: [{ action: "shell", resource: "*", effect: "ask" }],
  }))
  const { app, updates, permissions } = acpClient("shell-local-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: false, fs: { readTextFile: false, writeTextFile: false } },
        clientInfo: { name: "shell-local-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Run the shell locally" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.equal(permissions.length, 1)
    const toolText = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(toolText, /local-shell/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

test("tools.shell.mode=local forces local execution with a terminal-capable client", async () => {
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) return { body: textStream("forced local done") }
    return { body: toolStream("call_shell_forced", "shell", { command: "printf 'forced-local'" }) }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      tools: { shell: { mode: "local" } },
      permissions: [{ action: "shell", resource: "*", effect: "ask" }],
    }),
  )
  const { app, updates } = acpClient("shell-forced-local-test")
  const terminals = installFakeTerminal(app)
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "shell-forced-local-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Run the shell locally" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.equal(terminals.size, 0)
    const toolText = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(toolText, /forced-local/)
  } finally {
    for (const entry of terminals.values()) entry.child.kill("SIGTERM")
    await harness.stop()
    await provider.close()
  }
})

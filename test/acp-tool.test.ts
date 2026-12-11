import { test } from "node:test"
import assert from "node:assert/strict"
import { existsSync, readFileSync } from "node:fs"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("ACP tool call asks permission, writes a file, and returns the tool update", async () => {
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) return { body: textStream("Tool done") }
    return { body: toolStream("call_write", "write", { path: "smoke.txt", content: "hello from tool" }) }
  })
  const harness = spawnHarness(providerConfig(provider.url, {
    permissions: [{ action: "edit", resource: "*", effect: "ask" }],
  }))
  const { app, updates, permissions } = acpClient("tool-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true, fs: { readTextFile: false, writeTextFile: false } },
        clientInfo: { name: "tool-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Write smoke.txt" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.equal(permissions.length, 1)
    assert.match(permissions[0].title, /write|edit/)
    assert.equal(existsSync(join(harness.dir, "smoke.txt")), true)
    assert.equal(readFileSync(join(harness.dir, "smoke.txt"), "utf8"), "hello from tool")
    assert.ok(updates.some((update) => update.sessionUpdate === "tool_call"))
    assert.ok(updates.some((update) => update.sessionUpdate === "tool_call_update" && update.status === "completed"))
  } finally {
    await harness.stop()
    await provider.close()
  }
})

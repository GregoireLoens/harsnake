import { test } from "node:test"
import assert from "node:assert/strict"
import { existsSync } from "node:fs"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("ACP permission rejection fails the tool and keeps the turn alive", async () => {
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) {
      return { body: textStream("permission denied handled") }
    }
    return { body: toolStream("call_denied", "write", { path: "denied.txt", content: "nope" }) }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      permissions: [{ action: "edit", resource: "*", effect: "ask" }],
    }),
  )
  const { app, updates, permissions } = acpClient("permission-denied-test", { permission: "reject" })
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "permission-denied-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Write the denied file" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.equal(permissions.length, 1)
    assert.equal(existsSync(join(harness.dir, "denied.txt")), false)
    assert.ok(
      updates.some((update) => update.sessionUpdate === "tool_call_update" && update.status === "failed"),
      "expected a failed tool update",
    )
  } finally {
    await harness.stop()
    await provider.close()
  }
})

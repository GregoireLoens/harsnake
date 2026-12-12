import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdtempSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("session survives kill -9 and can be loaded and prompted again", async () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-crash-"))
  const db = join(dir, "harsnake.db")
  let fast = false
  const provider = await fakeProvider(async () => {
    if (!fast) await new Promise((resolve) => setTimeout(resolve, 5000))
    return { body: textStream("after crash") }
  })
  let sessionID = ""
  const first = spawnHarness(providerConfig(provider.url), { dir, db })
  try {
    const { app } = acpClient("crash-first")
    await app.connectWith(acpStream(first) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "crash-first", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: dir, mcpServers: [] })
      sessionID = created.sessionId
      void ctx.request(methods.agent.session.prompt, {
        sessionId: sessionID,
        prompt: [{ type: "text", text: "slow turn" }],
      }).catch(() => {})
      await new Promise((resolve) => setTimeout(resolve, 500))
      first.child.kill("SIGKILL")
    })
  } finally {
    await first.stop()
  }

  fast = true
  const second = spawnHarness(providerConfig(provider.url), { dir, db })
  const { app, updates } = acpClient("crash-second")
  try {
    await app.connectWith(acpStream(second) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "crash-second", version: "0" },
      })
      const loaded = await ctx.request(methods.agent.session.load, { sessionId: sessionID, cwd: dir, mcpServers: [] })
      assert.ok(loaded)
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: sessionID,
        prompt: [{ type: "text", text: "after crash" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(updates.some((update) => update.sessionUpdate === "user_message_chunk"))
  } finally {
    await second.stop()
    await provider.close()
  }
})

import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("ACP session/fork creates an independent session", async () => {
  let reply = 0
  const provider = await fakeProvider(() => ({ body: textStream(`reply ${++reply}`) }))
  const harness = spawnHarness(providerConfig(provider.url))
  const { app } = acpClient("fork-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "fork-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const original = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "original turn" }],
      })
      assert.equal(original.stopReason, "end_turn")

      const forked = await (ctx.request as any)("session/fork", {
        sessionId: created.sessionId,
        cwd: harness.dir,
        mcpServers: [],
      })
      assert.ok(forked.sessionId)
      assert.notEqual(forked.sessionId, created.sessionId)
      assert.equal(forked.modes.currentModeId, "build")

      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: forked.sessionId,
        prompt: [{ type: "text", text: "fork turn" }],
      })
      assert.equal(response.stopReason, "end_turn")

      const list = await ctx.request(methods.agent.session.list, { cwd: harness.dir })
      assert.ok(list.sessions.some((session: any) => session.sessionId === forked.sessionId))
    })
    assert.ok(reply >= 2, `expected original and fork turns; got ${reply}`)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

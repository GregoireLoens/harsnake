import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("session/list paginates with cursors", async () => {
  const provider = await fakeProvider(() => ({ body: textStream("ok") }))
  const harness = spawnHarness(providerConfig(provider.url))
  const { app } = acpClient("list-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "list-test", version: "0" },
      })
      for (let index = 0; index < 3; index++) {
        await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      }
      const first = await ctx.request(methods.agent.session.list, { cwd: harness.dir, _meta: { limit: 1 } })
      assert.equal(first.sessions.length, 1)
      assert.ok(first.nextCursor)
      const second = await ctx.request(methods.agent.session.list, {
        cwd: harness.dir,
        _meta: { limit: 1 },
        cursor: first.nextCursor,
      })
      assert.equal(second.sessions.length, 1)
      assert.notEqual(second.sessions[0].sessionId, first.sessions[0].sessionId)
    })
  } finally {
    await harness.stop()
    await provider.close()
  }
})

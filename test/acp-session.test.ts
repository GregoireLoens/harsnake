import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("ACP session/list and session/delete are wired to Core", async () => {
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
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const listed = await ctx.request(methods.agent.session.list, { cwd: harness.dir })
      assert.ok(listed.sessions.some((session: any) => session.sessionId === created.sessionId))
      const deleted = await ctx.request(methods.agent.session.delete, { sessionId: created.sessionId })
      assert.deepEqual(deleted, {})
      await assert.rejects(
        () => ctx.request(methods.agent.session.load, { sessionId: created.sessionId, cwd: harness.dir, mcpServers: [] }),
        /Unknown session/,
      )
    })
  } finally {
    await harness.stop()
    await provider.close()
  }
})

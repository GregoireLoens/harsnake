import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("ACP text prompt streams agent_message_chunk and ends the turn", async () => {
  const provider = await fakeProvider(() => ({ body: textStream("Hello from ACP") }))
  const harness = spawnHarness(providerConfig(provider.url))
  const { app, updates } = acpClient("text-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      const init = await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true, fs: { readTextFile: false, writeTextFile: false } },
        clientInfo: { name: "text-test", version: "0" },
      })
      assert.equal(init.agentInfo.name, "harsnake")
      assert.equal(init.agentCapabilities.loadSession, true)

      const created = await ctx.request(methods.agent.session.new, {
        cwd: harness.dir,
        mcpServers: [],
      })
      assert.match(created.sessionId, /^ses_/)

      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Say hello" }],
      })
      assert.equal(response.stopReason, "end_turn")
      assert.equal(response._meta?.["harsnake/usage"]?.input, 10)
      assert.equal(response._meta?.["harsnake/usage"]?.output, 5)
    })
    const text = updates
      .filter((update) => update.sessionUpdate === "agent_message_chunk")
      .map((update) => update.content?.text ?? "")
      .join("")
    assert.equal(text, "Hello from ACP")
    assert.equal(provider.calls, 1)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

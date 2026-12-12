import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("ACP text prompt streams agent_message_chunk and ends the turn", async () => {
  const names: string[] = []
  const provider = await fakeProvider((body) => {
    if (names.length === 0) names.push(...(body.tools ?? []).map((entry: any) => entry.function?.name).filter(Boolean))
    return { body: textStream("Hello from ACP") }
  })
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
      assert.equal(created.configOptions?.[0]?.id, "model")
      assert.equal(created.configOptions?.[0]?.currentValue, "local/qwen")
      assert.ok(created.configOptions?.[0]?.options?.some((option: any) => option.value === "local/qwen"))

      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Say hello" }],
      })
      assert.equal(response.stopReason, "end_turn")
      const usage = response._meta?.["harsnake/usage"]
      assert.equal(usage?.input, 10)
      assert.equal(usage?.output, 5)
      assert.ok(usage?.ledger, "context ledger missing")
      assert.ok(usage.ledger.total >= 0)
      assert.equal(usage.ledger.budget, 32768)
      assert.ok(usage.ledger.sections.tools > 0)
      assert.ok(Array.isArray(usage.ledger.buckets))
      assert.ok(usage.ledger.buckets.length > 0)
    })
    const text = updates
      .filter((update) => update.sessionUpdate === "agent_message_chunk")
      .map((update) => update.content?.text ?? "")
      .join("")
    assert.equal(text, "Hello from ACP")
    assert.equal(provider.calls, 1)
    assert.ok(!names.includes("execute"), `Code Mode must be opt-in, got ${names.join(",")}`)
    assert.ok(names.includes("read") && names.includes("shell"), `direct tools missing: ${names.join(",")}`)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

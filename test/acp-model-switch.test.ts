import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("ACP config options expose and switch models", async () => {
  const models: string[] = []
  const provider = await fakeProvider((body) => {
    models.push(body.model)
    return { body: textStream("model switched") }
  })
  const config = providerConfig(provider.url)
  config.providers.local.models.qwen2 = {
    ...config.providers.local.models.qwen,
    modelID: "qwen2",
    name: "Qwen 2",
  }
  const harness = spawnHarness(config)
  const { app } = acpClient("model-switch-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "model-switch-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const option = created.configOptions?.find((item: any) => item.id === "model")
      assert.ok(option)
      assert.ok(option.options.some((item: any) => item.value === "local/qwen2"))
      const switched = await ctx.request(methods.agent.session.setConfigOption, {
        sessionId: created.sessionId,
        configId: "model",
        value: "local/qwen2",
      })
      assert.equal(switched.configOptions?.find((item: any) => item.id === "model")?.currentValue, "local/qwen2")
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Use the switched model" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(models.includes("qwen2"), `provider saw models: ${models.join(",")}`)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

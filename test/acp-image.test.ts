import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

const png =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC"

test("ACP forwards image prompt blocks to the provider", async () => {
  const bodies: any[] = []
  const provider = await fakeProvider((body) => {
    bodies.push(body)
    return { body: textStream("image seen") }
  })
  const config = providerConfig(provider.url)
  config.providers.local.models.qwen.capabilities.input = ["text", "image"]
  const harness = spawnHarness(config)
  const { app } = acpClient("image-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      const initialized = await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "image-test", version: "0" },
      })
      assert.equal(initialized.agentCapabilities.promptCapabilities.image, true)
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [
          { type: "text", text: "Describe the image" },
          { type: "image", data: png, mimeType: "image/png" },
        ],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.equal(bodies.length, 1)
    const serialized = JSON.stringify(bodies[0])
    assert.match(serialized, /image_url|image/)
    assert.match(serialized, new RegExp(png.slice(0, 32)))
  } finally {
    await harness.stop()
    await provider.close()
  }
})

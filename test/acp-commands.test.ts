import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdirSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("ACP advertises and executes project commands", async () => {
  const prompts: string[] = []
  const models: string[] = []
  const provider = await fakeProvider((body) => {
    models.push(body.model)
    const user = [...(body.messages ?? [])].reverse().find((message: any) => message.role === "user")
    if (user) prompts.push(String(user.content))
    return { body: textStream("command done") }
  })
  const config = providerConfig(provider.url)
  config.providers.local.models.qwen2 = {
    ...config.providers.local.models.qwen,
    modelID: "qwen2",
    name: "Qwen 2",
  }
  const harness = spawnHarness(config)
  const dir = join(harness.dir, ".harsnake", "commands")
  mkdirSync(dir, { recursive: true })
  writeFileSync(
    join(dir, "review.md"),
    `---
description: Review a change
agent: plan
model: local/qwen2
---
Review $ARGUMENTS
`,
  )
  const { app, updates } = acpClient("commands-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "commands-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const commandUpdate = updates.find((update) => update.sessionUpdate === "available_commands_update")
      assert.ok(commandUpdate)
      assert.ok(commandUpdate.availableCommands.some((command: any) => command.name === "review"))
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "/review the diff" }],
      })
      assert.equal(response.stopReason, "end_turn")
      const switched = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "/model local/qwen" }],
      })
      assert.equal(switched.stopReason, "end_turn")
    })
    assert.ok(prompts.some((text) => text.includes("Review the diff")), prompts.join("\n"))
    assert.ok(models.includes("qwen2"), models.join(","))
  } finally {
    await harness.stop()
    await provider.close()
  }
})

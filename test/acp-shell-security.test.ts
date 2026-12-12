import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("shell blocks privileged and destructive commands", async () => {
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) {
      return { body: textStream("unsafe handled") }
    }
    return { body: toolStream("unsafe_shell", "shell", { command: "sudo echo should-not-run" }) }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      permissions: [{ action: "shell", resource: "*", effect: "allow" }],
    }),
  )
  const { app, updates } = acpClient("shell-security-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "shell-security-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Run an unsafe command" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    await new Promise((resolve) => setTimeout(resolve, 300))
    const output = JSON.stringify(updates)
    assert.match(output, /blocked by safety policy/)
    assert.ok(
      updates.some((update) => update.sessionUpdate === "tool_call_update" && update.status === "failed"),
    )
  } finally {
    await harness.stop()
    await provider.close()
  }
})

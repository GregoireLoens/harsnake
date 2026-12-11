import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import {
  acpClient,
  acpStream,
  fakeProvider,
  installFakeTerminal,
  providerConfig,
  spawnHarness,
  textStream,
  toolStream,
} from "./helpers"

test("ACP shell uses the client terminal and asks permission", async () => {
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) return { body: textStream("Shell done") }
    return { body: toolStream("call_shell", "shell", { command: "printf 'hello-shell'" }) }
  })
  const harness = spawnHarness(providerConfig(provider.url, {
    permissions: [{ action: "shell", resource: "*", effect: "ask" }],
  }))
  const { app, updates, permissions } = acpClient("shell-test")
  const terminals = installFakeTerminal(app)
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true, fs: { readTextFile: false, writeTextFile: false } },
        clientInfo: { name: "shell-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Run the shell" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.equal(permissions.length, 1)
    assert.match(permissions[0].title, /shell/)
    const toolText = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(toolText, /hello-shell/)
    assert.equal(terminals.size, 0)
  } finally {
    for (const entry of terminals.values()) entry.child.kill("SIGTERM")
    await harness.stop()
    await provider.close()
  }
})

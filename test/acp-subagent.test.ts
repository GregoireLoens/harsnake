import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("ACP exposes the subagent tool and can run a child turn", async () => {
  const provider = await fakeProvider((body) => {
    const system = String(body.messages?.[0]?.content ?? "")
    const isChild = system.includes("general-purpose agent") || system.includes("delegated task")
    const toolResults = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (isChild) return { body: textStream("child hello") }
    if (toolResults === 0) {
      return {
        body: toolStream("call_subagent", "subagent", {
          agent: "general",
          description: "child task",
          prompt: "Say child hello",
        }),
      }
    }
    return { body: textStream("parent done") }
  })
  const harness = spawnHarness(providerConfig(provider.url))
  const { app, updates } = acpClient("subagent-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "subagent-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Delegate this" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    const text = updates
      .filter((update) => update.sessionUpdate === "agent_message_chunk")
      .map((update) => update.content?.text ?? "")
      .join("")
    assert.match(text, /parent done/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("ACP Code Mode agents expose llm() inside execute", async () => {
  const toolMessages: any[] = []
  const provider = await fakeProvider((body) => {
    const inner = !body.tools?.length && JSON.stringify(body.messages ?? []).includes("code-mode-llm")
    if (inner) {
      return { body: textStream("agent-llm-ok") }
    }
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool")
    if (results.length === 0) {
      return {
        body: toolStream("cm_agent_1", "execute", {
          code: "const answer = await llm('code-mode-llm'); return { answer }",
        }),
      }
    }
    toolMessages.push(results.at(-1))
    return { body: textStream("agents done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      codemode: { enabled: true, agents: true },
    }),
  )
  const { app } = acpClient("codemode-agents-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "codemode-agents-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Use llm() inside Code Mode" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.equal(toolMessages.length, 1)
    assert.deepEqual(JSON.parse(toolMessages[0].content), { answer: "agent-llm-ok" })
  } finally {
    await harness.stop()
    await provider.close()
  }
})

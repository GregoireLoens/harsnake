import { test } from "node:test"
import assert from "node:assert/strict"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("ACP full Code Mode exposes path, Bun and a persistent REPL", async () => {
  const tools: any[] = []
  const toolMessages: any[] = []
  const provider = await fakeProvider((body) => {
    if (tools.length === 0) tools.push(...(body.tools ?? []))
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool")
    if (results.length === 0) {
      return {
        body: toolStream("cm_full_1", "execute", {
          code: [
            "const joined = path.join('nested', 'full.txt')",
            "const written = await Bun.write(joined, 'hello full')",
            "const first = await Bun.file(joined).text()",
            "return { joined, written, first }",
          ].join("\n"),
        }),
      }
    }
    if (results.length === 1) {
      toolMessages.push(results[0])
      return {
        body: toolStream("cm_full_2", "execute", {
          code: "return { joined, first, repl: true }",
        }),
      }
    }
    toolMessages.push(results.at(-1))
    return { body: textStream("Full Code Mode done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      codemode: { enabled: true },
      permissions: [
        { action: "read", resource: "*", effect: "ask" },
        { action: "write", resource: "*", effect: "ask" },
      ],
    }),
  )
  const { app, permissions } = acpClient("codemode-full-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "codemode-full-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Use full Code Mode to write and read a file" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })

    const execute = tools.find((tool: any) => tool.function?.name === "execute")
    assert.ok(execute, `execute missing: ${tools.map((tool: any) => tool.function?.name).join(",")}`)
    assert.match(execute.function.description, /Persistent REPL/)
    assert.match(execute.function.description, /Bun\.file|Bun\.write/)
    assert.ok(execute.function.parameters?.properties?.timeout, "full Code Mode should expose timeout")
    assert.ok(execute.function.parameters?.properties?.background, "full Code Mode should expose background")
    assert.ok(permissions.some((permission) => /write|full\.txt/.test(permission.title)))

    const first = JSON.parse(toolMessages[0].content)
    const second = JSON.parse(toolMessages[1].content)
    assert.equal(first.first, "hello full")
    assert.equal(first.joined, "nested/full.txt")
    assert.equal(second.first, "hello full")
    assert.equal(second.joined, "nested/full.txt")
    assert.equal(second.repl, true)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

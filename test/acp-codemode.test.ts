import { test } from "node:test"
import assert from "node:assert/strict"
import { writeFileSync } from "node:fs"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("ACP Code Mode is opt-in through execute with a filtered catalog", async () => {
  const names: string[] = []
  const provider = await fakeProvider((body) => {
    if (names.length === 0) names.push(...(body.tools ?? []).map((entry: any) => entry.function?.name).filter(Boolean))
    const toolResults = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (toolResults === 0) {
      return {
        body: toolStream("code_1", "execute", {
          code: "const r = await tools.read({ path: 'hello.txt' }); return r",
        }),
      }
    }
    return { body: textStream("Code Mode done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      codemode: { enabled: true },
      permissions: [{ action: "read", resource: "*", effect: "ask" }],
    }),
  )
  writeFileSync(join(harness.dir, "hello.txt"), "hello codemode")
  const { app, updates, permissions } = acpClient("codemode-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "codemode-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Use Code Mode to read hello.txt" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(names.includes("execute"), `expected execute tool, got ${names.join(",")}`)
    assert.ok(!names.includes("read"), `read should be inside Code Mode, got ${names.join(",")}`)
    assert.ok(permissions.some((permission) => /read|hello/.test(permission.title)))
    const toolText = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(toolText, /hello codemode/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

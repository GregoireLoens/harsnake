import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("ACP loads an explicitly configured skill through the skill tool", async () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-skill-"))
  const skillDir = join(dir, "test-skill")
  mkdirSync(skillDir, { recursive: true })
  writeFileSync(
    join(skillDir, "SKILL.md"),
    `---
name: test-skill
description: A test skill loaded by Harsnake.
---
# Test skill

The magic value is skill-ok.
`,
  )
  const toolMessages: any[] = []
  const provider = await fakeProvider((body) => {
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool")
    if (results.length === 0) {
      return { body: toolStream("call_skill", "skill", { id: "test-skill" }) }
    }
    toolMessages.push(results.at(-1))
    return { body: textStream("skill done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      skills: [skillDir],
      permissions: [{ action: "skill", resource: "*", effect: "ask" }],
    }),
    { dir },
  )
  const { app, permissions } = acpClient("skill-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "skill-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Load the test skill" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(permissions.some((permission) => /skill|test-skill/.test(permission.title)))
    assert.equal(toolMessages.length, 1)
    const content = JSON.stringify(toolMessages[0].content)
    assert.match(content, /skill-ok/)
    assert.match(content, /Test skill/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

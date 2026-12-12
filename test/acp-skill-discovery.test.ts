import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdirSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("skills under .harsnake/skills are discovered automatically", async () => {
  const toolMessages: any[] = []
  const provider = await fakeProvider((body) => {
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool")
    if (results.length === 0) return { body: toolStream("auto_skill", "skill", { id: "auto-skill" }) }
    toolMessages.push(results.at(-1))
    return { body: textStream("auto skill done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      permissions: [{ action: "skill", resource: "*", effect: "ask" }],
    }),
  )
  const dir = join(harness.dir, ".harsnake", "skills", "auto-skill")
  mkdirSync(dir, { recursive: true })
  writeFileSync(
    join(dir, "SKILL.md"),
    `---
name: auto-skill
description: Discovered from the project
---
# Auto skill

The magic value is auto-discovered.
`,
  )
  const { app, permissions } = acpClient("skill-discovery-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "skill-discovery-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Load the auto skill" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(permissions.some((permission) => /skill|auto-skill/.test(permission.title)))
    assert.match(JSON.stringify(toolMessages), /auto-discovered/)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

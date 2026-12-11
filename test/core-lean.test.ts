import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("core-lean profile starts ACP with a reduced dependency set and toolset", async () => {
  const pkg = JSON.parse(readFileSync(join(process.cwd(), "package.json"), "utf8"))
  for (const removed of ["@opencode/ai", "@effect/platform-node", "@effect/sql-sqlite-node", "drizzle-orm"]) {
    assert.equal(pkg.dependencies[removed], undefined, `${removed} should not be a direct dependency`)
  }

  const names: string[] = []
  const provider = await fakeProvider((body) => {
    if (names.length === 0) names.push(...(body.tools ?? []).map((entry: any) => entry.function?.name).filter(Boolean))
    return { body: textStream("lean ok") }
  })
  const config = providerConfig(provider.url, { core: { profile: "lean" } })
  const harness = spawnHarness(config)
  const { app } = acpClient("lean-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "lean-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Say lean" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(names.includes("read"), `read missing: ${names.join(",")}`)
    assert.ok(names.includes("shell"), `shell missing: ${names.join(",")}`)
    assert.ok(!names.includes("execute"), `Code Mode should be off: ${names.join(",")}`)
    assert.ok(!names.includes("artifact_create"), `artifact tool leaked: ${names.join(",")}`)
    assert.ok(!names.includes("worktree_create"), `worktree tool leaked: ${names.join(",")}`)
  } finally {
    await harness.stop()
    await provider.close()
  }
})

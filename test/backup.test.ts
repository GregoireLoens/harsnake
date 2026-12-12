import { test } from "node:test"
import assert from "node:assert/strict"
import { copyFileSync, mkdtempSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("a closed SQLite database can be backed up and restored", async () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-backup-"))
  const db = join(dir, "harsnake.db")
  const backup = join(dir, "backup.db")
  const provider = await fakeProvider(() => ({ body: textStream("backup ok") }))
  const first = spawnHarness(providerConfig(provider.url), { dir, db })
  let sessionID = ""
  try {
    const { app } = acpClient("backup-first")
    await app.connectWith(acpStream(first) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "backup-first", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: dir, mcpServers: [] })
      sessionID = created.sessionId
      await ctx.request(methods.agent.session.prompt, {
        sessionId: sessionID,
        prompt: [{ type: "text", text: "before backup" }],
      })
    })
  } finally {
    await first.stop()
  }
  copyFileSync(db, backup)
  const second = spawnHarness(providerConfig(provider.url), { dir, db: backup })
  const { app, updates } = acpClient("backup-second")
  try {
    await app.connectWith(acpStream(second) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "backup-second", version: "0" },
      })
      await ctx.request(methods.agent.session.load, { sessionId: sessionID, cwd: dir, mcpServers: [] })
    })
    assert.ok(updates.some((update) => update.sessionUpdate === "user_message_chunk"))
  } finally {
    await second.stop()
    await provider.close()
  }
})

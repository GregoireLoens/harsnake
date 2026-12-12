import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdtempSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream } from "./helpers"

test("ACP session/load replays history after a process restart", async () => {
  const provider = await fakeProvider(() => ({ body: textStream("Persisted hello") }))
  const dir = mkdtempSync(join(tmpdir(), "harsnake-resume-"))
  const db = join(dir, "harsnake.db")
  let sessionID = ""

  const first = spawnHarness(providerConfig(provider.url), { dir, db })
  try {
    const { app } = acpClient("resume-first")
    await app.connectWith(acpStream(first) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true, fs: { readTextFile: false, writeTextFile: false } },
        clientInfo: { name: "resume-first", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: dir, mcpServers: [] })
      sessionID = created.sessionId
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: sessionID,
        prompt: [{ type: "text", text: "Remember this" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
  } finally {
    await first.stop()
  }

  const second = spawnHarness(providerConfig(provider.url), { dir, db })
  const { app, updates } = acpClient("resume-second")
  try {
    await app.connectWith(acpStream(second) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true, fs: { readTextFile: false, writeTextFile: false } },
        clientInfo: { name: "resume-second", version: "0" },
      })
      const loaded = await ctx.request(methods.agent.session.load, { sessionId: sessionID, cwd: dir, mcpServers: [] })
      assert.equal(loaded.configOptions?.[0]?.id, "model")
    })
    assert.ok(updates.some((update) => update.sessionUpdate === "user_message_chunk"))
    assert.ok(updates.some((update) => update.sessionUpdate === "agent_message_chunk"))
    const replayText = updates
      .filter((update) => update.sessionUpdate === "agent_message_chunk")
      .map((update) => update.content?.text ?? "")
      .join("")
    assert.match(replayText, /Persisted hello/)
  } finally {
    await second.stop()
    await provider.close()
  }
})

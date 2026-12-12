import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdtempSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

test("session/load replays tool calls and outputs after restart", async () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-resume-tool-"))
  const db = join(dir, "harsnake.db")
  let sessionID = ""
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) {
      return { body: textStream("tool turn done") }
    }
    return { body: toolStream("resume_write", "write", { path: "resume.txt", content: "resume-tool" }) }
  })
  const first = spawnHarness(
    providerConfig(provider.url, { permissions: [{ action: "edit", resource: "*", effect: "ask" }] }),
    { dir, db },
  )
  try {
    const { app } = acpClient("resume-tool-first")
    await app.connectWith(acpStream(first) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "resume-tool-first", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: dir, mcpServers: [] })
      sessionID = created.sessionId
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: sessionID,
        prompt: [{ type: "text", text: "Write resume.txt" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
  } finally {
    await first.stop()
  }

  const second = spawnHarness(
    providerConfig(provider.url, { permissions: [{ action: "edit", resource: "*", effect: "ask" }] }),
    { dir, db },
  )
  const { app, updates } = acpClient("resume-tool-second")
  try {
    await app.connectWith(acpStream(second) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "resume-tool-second", version: "0" },
      })
      await ctx.request(methods.agent.session.load, { sessionId: sessionID, cwd: dir, mcpServers: [] })
    })
    assert.ok(updates.some((update) => update.sessionUpdate === "tool_call" && update.toolCallId === "resume_write"))
    assert.ok(
      updates.some(
        (update) =>
          update.sessionUpdate === "tool_call_update" &&
          update.toolCallId === "resume_write" &&
          update.status === "completed",
      ),
    )
    assert.match(JSON.stringify(updates), /resume-tool/)
  } finally {
    await second.stop()
    await provider.close()
  }
})

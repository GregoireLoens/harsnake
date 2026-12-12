import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdtempSync, symlinkSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

async function readPath(path: string, setup?: (dir: string) => void) {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-security-"))
  setup?.(dir)
  const provider = await fakeProvider((body) => {
    if (body.messages?.some((message: any) => message.role === "tool")) return { body: textStream("read done") }
    return { body: toolStream("security_read", "read", { path }) }
  })
  const harness = spawnHarness(providerConfig(provider.url), { dir })
  const { app, updates, permissions } = acpClient("security-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "security-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: dir, mcpServers: [] })
      await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: `Read ${path}` }],
      })
    })
    return { updates, permissions }
  } finally {
    await harness.stop()
    await provider.close()
  }
}

test("reading .env is not silent", async () => {
  const result = await readPath(".env", (dir) => writeFileSync(join(dir, ".env"), "SECRET=value\n"))
  assert.ok(
    result.permissions.some((permission) => /env|read/i.test(permission.title)) ||
      result.updates.some((update) => update.toolCallId === "security_read" && update.status === "failed"),
  )
})

test("reading a symlink outside the workspace is not silent", async () => {
  const result = await readPath("link", (dir) => symlinkSync("/etc/hostname", join(dir, "link")))
  assert.ok(
    result.permissions.length > 0 ||
      result.updates.some((update) => update.toolCallId === "security_read" && update.status === "failed"),
  )
})

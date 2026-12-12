import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { createServer } from "node:https"
import { fileURLToPath } from "node:url"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

const key = readFileSync(fileURLToPath(new URL("./fixtures/localhost-key.pem", import.meta.url)))
const cert = readFileSync(fileURLToPath(new URL("./fixtures/localhost-cert.pem", import.meta.url)))

test("ACP webfetch is opt-in, asks webfetch permission, and fetches HTTPS content", async () => {
  const requests: string[] = []
  const server = createServer({ key, cert }, (request, response) => {
    requests.push(`${request.method} ${request.url}`)
    response.writeHead(200, { "content-type": "text/html; charset=utf-8" })
    response.end("<html><body><h1>hello webfetch</h1></body></html>")
  })
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve))
  const port = (server.address() as any).port

  const names: string[] = []
  const provider = await fakeProvider((body) => {
    if (names.length === 0) names.push(...(body.tools ?? []).map((entry: any) => entry.function?.name).filter(Boolean))
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (results === 0) {
      return {
        body: toolStream("call_web", "webfetch", { url: `https://127.0.0.1:${port}/page`, format: "html" }),
      }
    }
    return { body: textStream("webfetch done") }
  })
  const harness = spawnHarness(
    providerConfig(provider.url, {
      tools: { web: { enabled: true } },
      permissions: [{ action: "webfetch", resource: "*", effect: "ask" }],
    }),
    { env: { NODE_TLS_REJECT_UNAUTHORIZED: "0" } },
  )
  const { app, updates, permissions } = acpClient("webfetch-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "webfetch-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Fetch the page" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    assert.ok(names.includes("webfetch"), `webfetch missing: ${names.join(",")}`)
    assert.ok(
      permissions.some((permission) => /network|webfetch/i.test(permission.title)),
      `permissions: ${permissions.map((permission) => permission.title).join(",")}`,
    )
    assert.deepEqual(requests, ["GET /page"])
    const output = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(output, /hello webfetch/)
  } finally {
    await harness.stop()
    await provider.close()
    await new Promise<void>((resolve) => server.close(() => resolve()))
  }
})

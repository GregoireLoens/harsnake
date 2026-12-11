import { test } from "node:test"
import assert from "node:assert/strict"
import { createServer } from "node:http"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, providerConfig, spawnHarness } from "./helpers"

test("ACP session/cancel interrupts a streaming turn", async () => {
  const server = createServer((req, res) => {
    let body = ""
    req.on("data", (chunk) => (body += chunk))
    req.on("end", () => {
      if (req.url?.endsWith("/models")) {
        res.writeHead(200, { "content-type": "application/json" })
        res.end(JSON.stringify({ data: [{ id: "qwen", object: "model" }] }))
        return
      }
      res.writeHead(200, { "content-type": "text/event-stream" })
      let index = 0
      const timer = setInterval(() => {
        index++
        res.write(
          `data: ${JSON.stringify({ choices: [{ delta: { content: `chunk ${index} ` }, index: 0 }] })}\n\n`,
        )
        if (index > 50) {
          clearInterval(timer)
          res.write(`data: ${JSON.stringify({ choices: [{ delta: {}, finish_reason: "stop", index: 0 }] })}\n\n`)
          res.end("data: [DONE]\n\n")
        }
      }, 50)
      res.on("close", () => clearInterval(timer))
    })
  })
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve))
  const url = `http://127.0.0.1:${(server.address() as any).port}/v1`
  const harness = spawnHarness(providerConfig(url))
  const { app, updates } = acpClient("cancel-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "cancel-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, { cwd: harness.dir, mcpServers: [] })
      const prompt = ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Stream forever" }],
      })
      const deadline = Date.now() + 10000
      while (!updates.some((update) => update.sessionUpdate === "agent_message_chunk")) {
        if (Date.now() > deadline) throw new Error("no first chunk")
        await new Promise((resolve) => setTimeout(resolve, 25))
      }
      await ctx.notify(methods.agent.session.cancel, { sessionId: created.sessionId })
      const response = await prompt
      assert.equal(response.stopReason, "cancelled")
    })
  } finally {
    await harness.stop()
    await new Promise<void>((resolve) => server.close(() => resolve()))
  }
})

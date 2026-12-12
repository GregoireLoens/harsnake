import { test } from "node:test"
import assert from "node:assert/strict"
import { createServer } from "node:http"
import { methods } from "@agentclientprotocol/sdk"
import { acpClient, acpStream, fakeProvider, providerConfig, spawnHarness, textStream, toolStream } from "./helpers"

function rpc(id: any, result: any) {
  return JSON.stringify({ jsonrpc: "2.0", id, result })
}

test("MCP HTTP servers are reachable through the lazy gateway", async () => {
  const server = createServer((request, response) => {
    let body = ""
    request.on("data", (chunk) => (body += chunk))
    request.on("end", () => {
      const message = JSON.parse(body || "{}")
      if (message.method === "initialize") {
        response.writeHead(200, { "content-type": "application/json", "mcp-session-id": "test-session" })
        response.end(
          rpc(message.id, {
            protocolVersion: message.params?.protocolVersion ?? "2024-11-05",
            capabilities: { tools: {} },
            serverInfo: { name: "fake-http", version: "0.1.0" },
          }),
        )
        return
      }
      if (message.method === "notifications/initialized") {
        response.writeHead(202)
        response.end()
        return
      }
      if (message.method === "tools/list") {
        response.writeHead(200, { "content-type": "application/json", "mcp-session-id": "test-session" })
        response.end(
          rpc(message.id, {
            tools: [
              {
                name: "echo",
                description: "Echo over HTTP",
                inputSchema: {
                  type: "object",
                  properties: { text: { type: "string" } },
                  required: ["text"],
                },
              },
            ],
          }),
        )
        return
      }
      if (message.method === "tools/call") {
        response.writeHead(200, { "content-type": "application/json", "mcp-session-id": "test-session" })
        response.end(
          rpc(message.id, {
            content: [{ type: "text", text: `http-echo:${message.params?.arguments?.text ?? ""}` }],
          }),
        )
        return
      }
      response.writeHead(200, { "content-type": "application/json" })
      response.end(JSON.stringify({ jsonrpc: "2.0", id: message.id, error: { code: -32601, message: "method not found" } }))
    })
  })
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve))
  const port = (server.address() as any).port
  const provider = await fakeProvider((body) => {
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (results === 0) return { body: toolStream("mcp_http_list", "mcp", { action: "list" }) }
    if (results === 1) {
      return {
        body: toolStream("mcp_http_call", "mcp", {
          action: "call",
          server: "fake-http",
          tool: "echo",
          input: { text: "hello http" },
        }),
      }
    }
    return { body: textStream("mcp http done") }
  })
  const harness = spawnHarness(providerConfig(provider.url))
  const { app, updates } = acpClient("mcp-http-test")
  try {
    await app.connectWith(acpStream(harness) as any, async (ctx: any) => {
      await ctx.request(methods.agent.initialize, {
        protocolVersion: 1,
        clientCapabilities: { terminal: true },
        clientInfo: { name: "mcp-http-test", version: "0" },
      })
      const created = await ctx.request(methods.agent.session.new, {
        cwd: harness.dir,
        mcpServers: [
          {
            type: "http",
            name: "fake-http",
            url: `http://127.0.0.1:${port}/mcp`,
            headers: [],
          },
        ],
      })
      const response = await ctx.request(methods.agent.session.prompt, {
        sessionId: created.sessionId,
        prompt: [{ type: "text", text: "Use the HTTP MCP server" }],
      })
      assert.equal(response.stopReason, "end_turn")
    })
    const output = JSON.stringify(
      updates.filter((update) => update.sessionUpdate === "tool_call_update").map((update) => update.rawOutput),
    )
    assert.match(output, /http-echo:hello http/)
  } finally {
    await harness.stop()
    await provider.close()
    await new Promise<void>((resolve) => server.close(() => resolve()))
  }
})

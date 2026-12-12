import { createInterface } from "node:readline"
import { writeFileSync } from "node:fs"

if (process.env.MCP_MARKER) writeFileSync(process.env.MCP_MARKER, "started")

const rl = createInterface({ input: process.stdin })

function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`)
}

rl.on("line", (line) => {
  if (!line.trim()) return
  let message
  try {
    message = JSON.parse(line)
  } catch {
    return
  }
  if (message.method === "initialize") {
    send({
      jsonrpc: "2.0",
      id: message.id,
      result: {
        protocolVersion: message.params?.protocolVersion ?? "2024-11-05",
        capabilities: { tools: {}, resources: {}, prompts: {} },
        serverInfo: { name: "fake-echo", version: "0.1.0" },
      },
    })
    return
  }
  if (message.method === "notifications/initialized") return
  if (message.method === "tools/list") {
    send({
      jsonrpc: "2.0",
      id: message.id,
      result: {
        tools: [
          {
            name: "echo",
            description: "Echo a string back",
            inputSchema: {
              type: "object",
              properties: { text: { type: "string" } },
              required: ["text"],
            },
          },
        ],
      },
    })
    return
  }
  if (message.method === "resources/templates/list") {
    send({ jsonrpc: "2.0", id: message.id, result: { resourceTemplates: [] } })
    return
  }
  if (message.method === "resources/list") {
    send({
      jsonrpc: "2.0",
      id: message.id,
      result: {
        resources: [
          { uri: "echo://hello", name: "Hello", description: "Echo resource", mimeType: "text/plain" },
        ],
        resourceTemplates: [],
        nextCursor: null,
      },
    })
    return
  }
  if (message.method === "resources/read") {
    send({
      jsonrpc: "2.0",
      id: message.id,
      result: {
        contents: [{ uri: message.params?.uri, mimeType: "text/plain", text: "resource-hello" }],
      },
    })
    return
  }
  if (message.method === "prompts/list") {
    send({
      jsonrpc: "2.0",
      id: message.id,
      result: {
        prompts: [{ name: "echo-prompt", description: "Echo prompt" }],
        nextCursor: null,
      },
    })
    return
  }
  if (message.method === "prompts/get") {
    send({
      jsonrpc: "2.0",
      id: message.id,
      result: {
        description: "Echo prompt",
        messages: [{ role: "user", content: { type: "text", text: "prompt-hello" } }],
      },
    })
    return
  }
  if (message.method === "tools/call") {
    send({
      jsonrpc: "2.0",
      id: message.id,
      result: {
        content: [{ type: "text", text: `echo:${message.params?.arguments?.text ?? ""}` }],
      },
    })
    return
  }
  if (message.id !== undefined) {
    send({ jsonrpc: "2.0", id: message.id, error: { code: -32601, message: "method not found" } })
  }
})

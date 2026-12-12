import { createServer, type IncomingMessage, type ServerResponse } from "node:http"
import { spawn, type ChildProcess } from "node:child_process"
import { Readable, Writable } from "node:stream"
import { mkdtempSync, mkdirSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { client, methods, ndJsonStream } from "@agentclientprotocol/sdk"

export type ProviderReply = {
  status?: number
  body: string
  headers?: Record<string, string>
}

export async function fakeProvider(handler: (body: any, call: number) => ProviderReply | Promise<ProviderReply>) {
  let calls = 0
  const requests: any[] = []
  const server = createServer((req: IncomingMessage, res: ServerResponse) => {
    let body = ""
    req.on("data", (chunk) => (body += chunk))
    req.on("end", async () => {
      if (req.url?.endsWith("/models")) {
        res.writeHead(200, { "content-type": "application/json" })
        res.end(JSON.stringify({ data: [{ id: "qwen", object: "model" }] }))
        return
      }
      calls++
      let parsed: any = {}
      try {
        parsed = JSON.parse(body || "{}")
      } catch {}
      requests.push(parsed)
      let reply: ProviderReply
      try {
        reply = await handler(parsed, calls)
      } catch (error) {
        res.writeHead(500, { "content-type": "application/json" })
        res.end(JSON.stringify({ error: String(error) }))
        return
      }
      res.writeHead(reply.status ?? 200, {
        "content-type": "text/event-stream",
        "cache-control": "no-cache",
        ...reply.headers,
      })
      res.end(reply.body)
    })
  })
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve))
  const port = (server.address() as any).port
  return {
    url: `http://127.0.0.1:${port}/v1`,
    requests,
    get calls() {
      return calls
    },
    close: () => new Promise<void>((resolve) => server.close(() => resolve())),
  }
}

export function sse(chunks: any[]): string {
  return `${chunks.map((chunk) => `data: ${JSON.stringify(chunk)}\n\n`).join("")}data: [DONE]\n\n`
}

export function textStream(text: string, usage = { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 }): string {
  return sse([
    { choices: [{ delta: { role: "assistant", content: text }, index: 0 }] },
    { choices: [{ delta: {}, finish_reason: "stop", index: 0 }], usage },
  ])
}

export function toolStream(id: string, name: string, args: unknown): string {
  return sse([
    {
      choices: [
        {
          delta: {
            role: "assistant",
            tool_calls: [{ index: 0, id, type: "function", function: { name, arguments: JSON.stringify(args) } }],
          },
          index: 0,
        },
      ],
    },
    {
      choices: [{ delta: {}, finish_reason: "tool_calls", index: 0 }],
      usage: { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 },
    },
  ])
}

export function providerConfig(baseURL: string, extra: any = {}) {
  return {
    model: "local/qwen",
    providers: {
      local: {
        name: "Local",
        package: "@opencode/ai/providers/openai-compatible",
        settings: { baseURL, provider: "local", apiKey: "test" },
        models: {
          qwen: {
            modelID: "qwen",
            name: "Qwen",
            capabilities: { tools: true, input: ["text"], output: ["text"] },
            limit: { context: 32768, output: 4096 },
            cost: { input: 0, output: 0 },
          },
        },
      },
    },
    ...extra,
  }
}

export type Harness = {
  child: ChildProcess
  dir: string
  db: string
  stop: () => Promise<void>
}

export function spawnHarness(config: any, options: { dir?: string; db?: string; logLevel?: string; env?: Record<string, string> } = {}): Harness {
  const dir = options.dir ?? mkdtempSync(join(tmpdir(), "harsnake-test-"))
  const db = options.db ?? join(dir, "harsnake.db")
  mkdirSync(join(dir, ".harsnake"), { recursive: true })
  const child = spawn(process.execPath, ["--import", "tsx", "src/main.ts", "acp"], {
    cwd: process.cwd(),
    env: {
      ...process.env,
      HARSNAKE_CONFIG_CONTENT: JSON.stringify(config),
      HARSNAKE_DB: db,
      HARSNAKE_LOG_LEVEL: options.logLevel ?? "error",
      ...options.env,
    },
    stdio: ["pipe", "pipe", "inherit"],
  })
  return {
    child,
    dir,
    db,
    stop: async () => {
      if (child.exitCode === null) {
        child.kill("SIGTERM")
        await new Promise<void>((resolve) => {
          const timer = setTimeout(() => {
            child.kill("SIGKILL")
            resolve()
          }, 3000)
          child.once("exit", () => {
            clearTimeout(timer)
            resolve()
          })
        })
      }
      if (!options.dir) rmSync(dir, { recursive: true, force: true })
    },
  }
}

export function acpClient(name: string, options: { permission?: "once" | "reject" } = {}) {
  const updates: any[] = []
  const permissions: any[] = []
  const app = client({ name })
  app.onNotification(methods.client.session.update, (ctx: any) => {
    updates.push(ctx.params.update)
  })
  app.onRequest(methods.client.session.requestPermission, async (ctx: any) => {
    permissions.push(ctx.params.toolCall)
    return { outcome: { outcome: "selected", optionId: options.permission ?? "once" } }
  })
  return { app, updates, permissions }
}

export function acpStream(harness: Harness) {
  return ndJsonStream(Writable.toWeb(harness.child.stdin as any) as any, Readable.toWeb(harness.child.stdout as any) as any)
}

export function installFakeTerminal(app: any) {
  const terminals = new Map<string, { child: ChildProcess; output: string; exit?: any; done: Promise<any> }>()
  let next = 1
  app.onRequest(methods.client.terminal.create, async (ctx: any) => {
    const id = `term_${next++}`
    const child = spawn(ctx.params.command, ctx.params.args ?? [], {
      cwd: ctx.params.cwd ?? process.cwd(),
      env: { ...process.env, ...Object.fromEntries((ctx.params.env ?? []).map((env: any) => [env.name, env.value])) },
    })
    let output = ""
    let resolveDone: (value: any) => void = () => {}
    const done = new Promise<any>((resolve) => (resolveDone = resolve))
    const entry = { child, output, done, exit: undefined as any }
    child.stdout.on("data", (chunk) => (entry.output += String(chunk)))
    child.stderr.on("data", (chunk) => (entry.output += String(chunk)))
    child.on("close", (code, signal) => {
      entry.exit = { exitCode: code, signal: signal ?? null }
      resolveDone(entry.exit)
    })
    terminals.set(id, entry)
    return { terminalId: id }
  })
  app.onRequest(methods.client.terminal.waitForExit, async (ctx: any) => {
    const entry = terminals.get(ctx.params.terminalId)
    if (!entry) throw new Error("unknown terminal")
    return await entry.done
  })
  app.onRequest(methods.client.terminal.output, async (ctx: any) => {
    const entry = terminals.get(ctx.params.terminalId)
    if (!entry) throw new Error("unknown terminal")
    return { output: entry.output, truncated: false, exitStatus: entry.exit }
  })
  app.onRequest(methods.client.terminal.kill, async (ctx: any) => {
    terminals.get(ctx.params.terminalId)?.child.kill("SIGTERM")
    return {}
  })
  app.onRequest(methods.client.terminal.release, async (ctx: any) => {
    const entry = terminals.get(ctx.params.terminalId)
    entry?.child.kill("SIGTERM")
    terminals.delete(ctx.params.terminalId)
    return {}
  })
  return terminals
}

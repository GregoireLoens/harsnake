import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { createServer } from "node:net"
import { homedir, tmpdir } from "node:os"
import { join } from "node:path"
import test from "node:test"
import { fakeProvider, providerConfig, textStream, toolStream } from "./helpers.js"

const VERSION = "0.18.2"

function paseoCli(): { path: string; version: string } | undefined {
  const candidates = [
    process.env.PASEO_CLI,
    join(homedir(), `.local/opt/paseo/${VERSION}/resources/bin/paseo`),
    `/Applications/Paseo.app/Contents/Resources/bin/paseo`,
  ].filter((candidate): candidate is string => typeof candidate === "string" && candidate.length > 0)
  for (const path of candidates) {
    if (!existsSync(path)) continue
    try {
      const version = execFileSync(path, ["--version"], { encoding: "utf8" }).trim()
      if (version === VERSION) return { path, version }
    } catch {
      // Try the next bundled CLI candidate.
    }
  }
  return undefined
}

function cleanEnv(): NodeJS.ProcessEnv {
  const env = { ...process.env }
  for (const key of Object.keys(env)) {
    if (key.startsWith("PASEO_")) delete env[key]
  }
  return env
}

async function freePort(): Promise<number> {
  return await new Promise((resolve) => {
    const server = createServer()
    server.listen(0, "127.0.0.1", () => {
      const address = server.address()
      const port = typeof address === "object" && address ? address.port : 0
      server.close(() => resolve(port))
    })
  })
}

async function waitFor<T>(read: () => T | undefined, timeoutMs: number): Promise<T> {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    const value = read()
    if (value !== undefined) return value
    await new Promise((resolve) => setTimeout(resolve, 500))
  }
  throw new Error("timed out waiting for Paseo")
}

const paseo = paseoCli()

test("ACP integration against Paseo 0.18.2", { skip: paseo ? false : "Paseo 0.18.2 is not installed" }, async () => {
  const home = mkdtempSync(join(tmpdir(), "harsnake-paseo-home-"))
  const work = mkdtempSync(join(tmpdir(), "harsnake-paseo-work-"))
  const provider = await fakeProvider((body) => {
    const results = (body.messages ?? []).filter((message: any) => message.role === "tool").length
    if (results === 0) {
      return { body: toolStream("paseo_shell", "shell", { command: "printf 'paseo-terminal' > paseo-terminal.txt" }) }
    }
    if (results === 1) {
      return { body: toolStream("paseo_write", "write", { path: "paseo-write.txt", content: "paseo-write" }) }
    }
    return { body: textStream("paseo done") }
  })
  const cli = paseo!.path
  const env = cleanEnv()
  const call = (args: string[]) =>
    execFileSync(cli, ["--home", home, ...args], { env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] })
  const bestEffort = (args: string[]) => {
    try {
      return call(args)
    } catch {
      return ""
    }
  }

  try {
    const port = await freePort()
    const config = {
      version: 1,
      daemon: {
        listen: `127.0.0.1:${port}`,
        relay: { enabled: false },
        mcp: { injectIntoAgents: false },
      },
      agents: {
        providers: {
          "harsnake-test": {
            extends: "acp",
            label: "Harsnake Test",
            command: [join(process.cwd(), "node_modules/.bin/tsx"), join(process.cwd(), "src/main.ts"), "acp"],
            env: {
              HARSNAKE_CONFIG_CONTENT: JSON.stringify(
                providerConfig(provider.url, {
                  core: { profile: "lean" },
                  permissions: [
                    { action: "shell", resource: "*", effect: "ask" },
                    { action: "edit", resource: "*", effect: "ask" },
                  ],
                }),
              ),
              HARSNAKE_DB: join(home, "harsnake.db"),
              HARSNAKE_LOG_LEVEL: "error",
            },
          },
        },
      },
    }
    mkdirSync(home, { recursive: true })
    writeFileSync(join(home, "config.json"), JSON.stringify(config, null, 2))
    bestEffort(["daemon", "stop"])
    call(["daemon", "start", "--timeout", "30"])

    await waitFor(() => {
      const providers = JSON.parse(call(["provider", "ls", "--json"]))
      const entry = providers.find((item: any) => item.provider === "harsnake-test")
      if (entry?.status === "unavailable") throw new Error("Paseo could not launch the Harsnake ACP provider")
      return entry?.status === "available" || entry?.status === "ready" ? entry : undefined
    }, 30_000)

    const created = JSON.parse(
      call(["run", "--provider", "harsnake-test", "--cwd", work, "--json", "--no-wait", "Run the Paseo integration"]),
    )
    const id = created.agentId as string
    assert.ok(id, "Paseo did not return an agent id")

    const permissions = new Set<string>()
    let finished: any
    const deadline = Date.now() + 60_000
    while (Date.now() < deadline) {
      const inspect = JSON.parse(call(["inspect", id, "--json"]))
      for (const pending of inspect.PendingPermissions ?? []) {
        if (permissions.has(pending.id)) continue
        call(["permit", "allow", id, pending.id])
        permissions.add(pending.tool)
      }
      const status = inspect.Status ?? inspect.status
      if (status === "idle") {
        finished = inspect
        break
      }
      if (status === "error") throw new Error(`Paseo agent failed: ${inspect.LastError ?? inspect.lastError}`)
      await new Promise((resolve) => setTimeout(resolve, 500))
    }
    assert.ok(finished, "Paseo agent did not finish")
    assert.equal(finished.Capabilities?.Streaming, true)
    assert.deepEqual(
      (finished.AvailableModes ?? []).map((mode: any) => mode.id).sort(),
      ["build", "explore", "plan"],
    )
    assert.ok(permissions.has("execute"), `shell permission missing: ${[...permissions].join(",")}`)
    assert.ok(permissions.has("edit"), `edit permission missing: ${[...permissions].join(",")}`)

    const logs = JSON.parse(call(["logs", id, "--json", "--tail", "80"]))
    const items = logs.items ?? []
    assert.ok(
      items.some((item: any) => item.type === "assistant_message" && item.text === "paseo done"),
      "Paseo did not receive the final assistant message",
    )
    const shell = items.find(
      (item: any) => item.type === "tool_call" && item.name === "execute" && item.status === "completed",
    )
    assert.ok(shell, "Paseo did not see the terminal-backed shell call")
    if (shell.detail?.output !== undefined) {
      assert.equal(shell.detail.output, "(no output, exit code 0)")
    }
    assert.ok(
      items.some((item: any) => item.type === "tool_call" && item.name === "edit" && item.status === "completed"),
      "Paseo did not see the write call",
    )
    assert.equal(readFileSync(join(work, "paseo-terminal.txt"), "utf8"), "paseo-terminal")
    assert.equal(readFileSync(join(work, "paseo-write.txt"), "utf8"), "paseo-write")
  } finally {
    bestEffort(["daemon", "stop"])
    await provider.close()
    rmSync(home, { recursive: true, force: true })
    rmSync(work, { recursive: true, force: true })
  }
})

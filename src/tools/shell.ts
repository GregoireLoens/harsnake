import { Effect, Schema } from "effect"
import { spawn } from "node:child_process"
import { Error as ToolError } from "@opencode/schema/tool"
import { Permission } from "@opencode/core/permission"

const MAX_OUTPUT = 8000

function shellCommand(): { command: string; args: (command: string) => string[] } {
  if (process.platform === "win32") return { command: "cmd.exe", args: (command) => ["/d", "/s", "/c", command] }
  return { command: process.env.SHELL || "/bin/sh", args: (command) => ["-lc", command] }
}

function withTimeout<T>(promise: Promise<T>, timeoutMs: number): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`Command timed out after ${timeoutMs}ms`)), timeoutMs)
    promise.then(
      (value) => {
        clearTimeout(timer)
        resolve(value)
      },
      (error) => {
        clearTimeout(timer)
        reject(error)
      },
    )
  })
}

function truncate(value: string): { text: string; truncated: boolean } {
  if (value.length <= MAX_OUTPUT) return { text: value, truncated: false }
  return { text: `${value.slice(0, MAX_OUTPUT)}\n… output truncated (${value.length} chars)`, truncated: true }
}

async function runLocal(command: string, cwd: string, timeoutMs: number): Promise<{ output: string; exitCode: number | null }> {
  const shell = shellCommand()
  return await new Promise((resolve, reject) => {
    const child = spawn(shell.command, shell.args(command), {
      cwd,
      env: process.env,
      stdio: ["ignore", "pipe", "pipe"],
    })
    let output = ""
    const timer = setTimeout(() => {
      child.kill("SIGTERM")
      setTimeout(() => child.kill("SIGKILL"), 1000).unref()
    }, timeoutMs)
    child.stdout.on("data", (chunk) => (output += String(chunk)))
    child.stderr.on("data", (chunk) => (output += String(chunk)))
    child.on("error", (error) => {
      clearTimeout(timer)
      reject(error)
    })
    child.on("close", (code) => {
      clearTimeout(timer)
      resolve({ output, exitCode: code })
    })
  })
}

export function makeShellTool(client: any, options: { codemode?: boolean; terminal?: boolean } = {}) {
  return {
    name: "shell",
    description:
      "Execute a shell command and return its output. Prefer dedicated tools when possible. Large output is truncated.",
    input: Schema.Struct({
      command: Schema.String.annotate({ description: "Command to execute" }),
      cwd: Schema.optional(Schema.String).annotate({ description: "Working directory (absolute)" }),
      timeoutMs: Schema.optional(Schema.Number).annotate({ description: "Timeout in milliseconds" }),
    }),
    options: { permission: "shell", codemode: options.codemode === true },
    execute: (input: { command: string; cwd?: string; timeoutMs?: number }, context: any) =>
      Effect.gen(function* () {
        const permission = yield* Permission.Service
        yield* permission
          .assert({
            action: "shell",
            resources: [input.command],
            save: ["*"],
            metadata: { command: input.command },
            ...Permission.invocation(context),
          })
          .pipe(
            Effect.catch((error: any) =>
              Effect.fail(new ToolError({ message: String(error?.message ?? error) })),
            ),
          )
        return yield* Effect.tryPromise({
          try: async () => {
          const cwd = input.cwd ?? process.cwd()
          const timeoutMs = Math.min(Math.max(input.timeoutMs ?? 120_000, 1_000), 600_000)
          const terminalCapable =
            options.terminal !== false && client && typeof client.createTerminal === "function"
          if (terminalCapable) {
            const shell = shellCommand()
            const handle = await client.createTerminal({
              sessionId: context.sessionID,
              command: shell.command,
              args: shell.args(input.command),
              cwd,
              outputByteLimit: 1_000_000,
            })
            try {
              let timedOut = false
              let exitCode: number | null = null
              try {
                const exit: any = await withTimeout(handle.waitForExit(), timeoutMs)
                exitCode = exit?.exitCode ?? null
              } catch {
                timedOut = true
                await handle.kill().catch(() => {})
              }
              const output = await handle.currentOutput().catch(() => ({ output: "", truncated: false }))
              const cut = truncate(output.output ?? "")
              return {
                content: [
                  {
                    type: "text" as const,
                    text: `${cut.text}${timedOut ? "\nCommand timed out" : ""}`,
                  },
                ],
                metadata: {
                  exitCode,
                  timedOut,
                  truncated: cut.truncated || output.truncated === true,
                  shell: "acp",
                },
              }
            } finally {
              await handle.release().catch(() => {})
            }
          }
          const result = await runLocal(input.command, cwd, timeoutMs)
          const cut = truncate(result.output)
          return {
            content: [{ type: "text" as const, text: cut.text }],
            metadata: { exitCode: result.exitCode, truncated: cut.truncated, shell: "local" },
          }
        },
          catch: (error) => new ToolError({ message: String(error instanceof Error ? error.message : error) }),
        })
      }),
  }
}

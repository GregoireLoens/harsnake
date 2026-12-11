import { existsSync, mkdirSync, readFileSync } from "node:fs"
import { homedir } from "node:os"
import { dirname, isAbsolute, join, resolve } from "node:path"
import { parse as parseJsonc, type ParseError } from "jsonc-parser"

export type LoadedConfig = {
  content: string | undefined
  file: string | undefined
  databasePath: string
  logLevel: "error" | "warn" | "info" | "debug" | "trace"
  logFormat: "text" | "json"
}

function env(name: string): string | undefined {
  const value = process.env[name]
  return value === undefined || value === "" ? undefined : value
}

function stateHome(): string {
  return env("XDG_STATE_HOME") ?? join(homedir(), ".local", "state")
}

function dataHome(): string {
  return env("XDG_DATA_HOME") ?? join(homedir(), ".local", "share")
}

function configHome(): string {
  return env("XDG_CONFIG_HOME") ?? join(homedir(), ".config")
}

function expandHome(input: string): string {
  if (input === "~") return homedir()
  if (input.startsWith("~/")) return join(homedir(), input.slice(2))
  return input
}

function substituteEnv(content: string): string {
  return content.replace(/\$\{([A-Za-z_][A-Za-z0-9_]*)\}/g, (_, name: string) => {
    const value = process.env[name]
    return value === undefined ? "" : value
  })
}

export function loadConfig(): LoadedConfig {
  const explicit = env("HARSNAKE_CONFIG")
  const project = resolve(process.cwd(), ".harsnake", "config.jsonc")
  const global = join(configHome(), "harsnake", "config.jsonc")
  const file = explicit
    ? resolve(expandHome(explicit))
    : existsSync(project)
      ? project
      : existsSync(global)
        ? global
        : undefined

  const inline = env("HARSNAKE_CONFIG_CONTENT")
  let content = inline ? substituteEnv(inline) : file ? substituteEnv(readFileSync(file, "utf8")) : undefined

  let parsed: any = undefined
  if (content) {
    const errors: ParseError[] = []
    parsed = parseJsonc(content, errors, { allowTrailingComma: true, disallowComments: false })
    if (errors.length > 0) {
      throw new Error(`Invalid Harsnake config${file ? ` at ${file}` : ""}`)
    }
  }

  const configuredDatabase = parsed?.storage?.path ? expandHome(parsed.storage.path) : undefined
  const databasePath = env("HARSNAKE_DB")
    ? resolve(expandHome(env("HARSNAKE_DB")!))
    : configuredDatabase
      ? resolve(isAbsolute(configuredDatabase) ? configuredDatabase : join(process.cwd(), configuredDatabase))
      : join(dataHome(), "harsnake", "harsnake.db")

  const logLevel = (env("HARSNAKE_LOG_LEVEL") ?? parsed?.logging?.level ?? "info") as LoadedConfig["logLevel"]
  const logFormat = (env("HARSNAKE_LOG_FORMAT") ?? parsed?.logging?.format ?? "text") as LoadedConfig["logFormat"]

  return { content, file, databasePath, logLevel, logFormat }
}

export function ensureParent(path: string): void {
  mkdirSync(dirname(path), { recursive: true })
}

export function stateDirectory(): string {
  return join(stateHome(), "harsnake")
}

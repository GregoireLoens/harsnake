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
  codemode: boolean
  codemodeAgents: boolean
  web: boolean
  profile: "lean" | "full"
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

function readConfigFile(path: string): any | undefined {
  if (!existsSync(path)) return undefined
  const content = substituteEnv(readFileSync(path, "utf8"))
  const errors: ParseError[] = []
  const parsed = parseJsonc(content, errors, { allowTrailingComma: true, disallowComments: false })
  if (errors.length > 0) throw new Error(`Invalid Harsnake config at ${path}`)
  return parsed
}

function mergeDeep(base: any, override: any): any {
  if (override === undefined) return base
  if (base === undefined) return override
  if (Array.isArray(base) || Array.isArray(override)) return override
  if (typeof base !== "object" || base === null || typeof override !== "object" || override === null) return override
  const result: Record<string, any> = { ...base }
  for (const [key, value] of Object.entries(override)) result[key] = mergeDeep(base[key], value)
  return result
}

export function loadConfig(): LoadedConfig {
  const explicit = env("HARSNAKE_CONFIG")
  const project = resolve(process.cwd(), ".harsnake", "config.jsonc")
  const global = join(configHome(), "harsnake", "config.jsonc")
  const explicitPath = explicit ? resolve(expandHome(explicit)) : undefined

  const globalConfig = readConfigFile(global)
  const projectConfig = readConfigFile(project)
  const explicitConfig = explicitPath ? readConfigFile(explicitPath) : undefined
  const inline = env("HARSNAKE_CONFIG_CONTENT")

  let inlineConfig: any | undefined
  if (inline) {
    const errors: ParseError[] = []
    inlineConfig = parseJsonc(substituteEnv(inline), errors, { allowTrailingComma: true, disallowComments: false })
    if (errors.length > 0) throw new Error("Invalid HARSNAKE_CONFIG_CONTENT")
  }

  let merged = mergeDeep(mergeDeep(globalConfig, projectConfig), explicitConfig)
  merged = mergeDeep(merged, inlineConfig)
  const content = merged === undefined ? undefined : JSON.stringify(merged)
  const file = explicitPath ?? (existsSync(project) ? project : existsSync(global) ? global : undefined)

  const configuredDatabase = merged?.storage?.path ? expandHome(merged.storage.path) : undefined
  const databasePath = env("HARSNAKE_DB")
    ? resolve(expandHome(env("HARSNAKE_DB")!))
    : configuredDatabase
      ? resolve(isAbsolute(configuredDatabase) ? configuredDatabase : join(process.cwd(), configuredDatabase))
      : join(dataHome(), "harsnake", "harsnake.db")

  const logLevel = (env("HARSNAKE_LOG_LEVEL") ?? merged?.logging?.level ?? "info") as LoadedConfig["logLevel"]
  const logFormat = (env("HARSNAKE_LOG_FORMAT") ?? merged?.logging?.format ?? "text") as LoadedConfig["logFormat"]
  const codemode = env("HARSNAKE_CODEMODE") ? env("HARSNAKE_CODEMODE") !== "0" : merged?.codemode?.enabled === true
  const codemodeAgents = env("HARSNAKE_CODEMODE_AGENTS")
    ? env("HARSNAKE_CODEMODE_AGENTS") !== "0"
    : merged?.codemode?.agents === true
  const web = env("HARSNAKE_WEB") ? env("HARSNAKE_WEB") !== "0" : merged?.tools?.web?.enabled === true
  const profile = (env("HARSNAKE_PROFILE") ?? merged?.core?.profile ?? "lean") as LoadedConfig["profile"]

  return { content, file, databasePath, logLevel, logFormat, codemode, codemodeAgents, web, profile }
}

export function ensureParent(path: string): void {
  mkdirSync(dirname(path), { recursive: true })
}

export function stateDirectory(): string {
  return join(stateHome(), "harsnake")
}

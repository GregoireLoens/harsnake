import { chmodSync, existsSync, mkdirSync, readFileSync } from "node:fs"
import { homedir } from "node:os"
import { dirname, isAbsolute, join, resolve } from "node:path"
import { parse as parseJsonc, type ParseError } from "jsonc-parser"

export type ModelContext = {
  context?: number
  output?: number
}

export type LoadedConfig = {
  content: string | undefined
  file: string | undefined
  databasePath: string
  logLevel: "error" | "warn" | "info" | "debug" | "trace"
  logFormat: "text" | "json"
  logRedact: boolean
  logFile?: string
  codemode: boolean
  codemodeAgents: boolean
  web: boolean
  profile: "lean" | "full"
  model?: string
  modelContext?: ModelContext
  compaction?: {
    auto?: boolean
    background?: boolean
    keep?: { tokens?: number }
    buffer?: number | string
  }
  toolOutput?: { maxLines?: number; maxBytes?: number }
  shell?: { mode: "auto" | "client" | "local"; maxOutputChars: number; timeoutMs: number }
  mcp: { enabled: boolean; allow: string[]; servers: Record<string, any> }
  models: Array<{ providerID: string; id: string; name: string; variants?: Array<{ id: string; name?: string }> }>
  acp: { maxMessageBytes: number; notificationQueue: number; permissionTimeoutMs: number }
}

function env(name: string): string | undefined {
  const value = process.env[name]
  return value === undefined || value === "" ? undefined : value
}

function stateHome(): string {
  return env("XDG_STATE_HOME") ?? join(homedir(), ".local", "state")
}

function dataHome(): string {
  return env("HARSNAKE_HOME") ?? env("XDG_DATA_HOME") ?? join(homedir(), ".local", "share")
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

/**
 * Core resolves Code Mode from its experimental flags. Harsnake's `codemode.enabled`
 * switch maps to full Code Mode: `path`/`Bun` globals plus the persistent REPL.
 * User `experimental` keys are preserved; the Harsnake switch wins for these two.
 */
export function coreConfigContent(config: LoadedConfig): string | undefined {
  if (!config.content && !config.codemode && !config.compaction && !config.toolOutput) return undefined
  const parsed = config.content ? JSON.parse(config.content) : {}
  if (config.codemode) {
    parsed.experimental = {
      ...(parsed.experimental ?? {}),
      full_codemode: true,
      codemode_repl: true,
      ...(config.codemodeAgents ? { codemode_agents: true } : {}),
    }
  }
  if (config.compaction) {
    parsed.compaction = {
      ...(parsed.compaction ?? {}),
      ...config.compaction,
    }
  }
  if (config.model) parsed.model = config.model
  if (config.toolOutput) {
    parsed.tool_output = {
      ...(parsed.tool_output ?? {}),
      ...(config.toolOutput.maxLines === undefined ? {} : { max_lines: config.toolOutput.maxLines }),
      ...(config.toolOutput.maxBytes === undefined ? {} : { max_bytes: config.toolOutput.maxBytes }),
    }
  }
  return JSON.stringify(parsed)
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
  const logRedact = merged?.logging?.redact !== false
  const logFile = merged?.logging?.file
    ? resolve(isAbsolute(expandHome(merged.logging.file)) ? expandHome(merged.logging.file) : expandHome(merged.logging.file))
    : undefined
  const codemode = env("HARSNAKE_CODEMODE") ? env("HARSNAKE_CODEMODE") !== "0" : merged?.codemode?.enabled === true
  const codemodeAgents = env("HARSNAKE_CODEMODE_AGENTS")
    ? env("HARSNAKE_CODEMODE_AGENTS") !== "0"
    : merged?.codemode?.agents === true
  const web = env("HARSNAKE_WEB") ? env("HARSNAKE_WEB") !== "0" : merged?.tools?.web?.enabled === true
  const profile = (env("HARSNAKE_PROFILE") ?? merged?.core?.profile ?? "lean") as LoadedConfig["profile"]

  const selectedModel = env("HARSNAKE_MODEL") ?? (typeof merged?.model === "string" ? merged.model : undefined)
  const [providerID, modelID] = selectedModel?.split("/") ?? []
  const modelInfo = providerID && modelID ? merged?.providers?.[providerID]?.models?.[modelID] : undefined
  const modelContext = modelInfo
    ? {
        context: modelInfo.limit?.context ?? modelInfo.context,
        output: modelInfo.limit?.output ?? modelInfo.output,
      }
    : undefined
  const rawCompaction = merged?.context?.compaction ?? merged?.compaction
  const rawToolOutput = merged?.tools?.tool_output ?? merged?.tool_output
  const toolOutput =
    rawToolOutput || merged?.context?.toolOutputMax !== undefined
      ? {
          ...(rawToolOutput?.maxLines === undefined && rawToolOutput?.max_lines === undefined
            ? {}
            : { maxLines: rawToolOutput.maxLines ?? rawToolOutput.max_lines }),
          ...(rawToolOutput?.maxBytes === undefined && rawToolOutput?.max_bytes === undefined
            ? {}
            : { maxBytes: rawToolOutput.maxBytes ?? rawToolOutput.max_bytes }),
          ...(rawToolOutput?.maxBytes === undefined &&
          rawToolOutput?.max_bytes === undefined &&
          merged?.context?.toolOutputMax !== undefined
            ? { maxBytes: Math.round(Number(merged.context.toolOutputMax) * 3.5) }
            : {}),
        }
      : undefined
  const rawShell = merged?.tools?.shell
  const shell = {
    mode: (rawShell?.mode ?? "auto") as "auto" | "client" | "local",
    maxOutputChars: Number(rawShell?.maxOutputChars ?? 8000),
    timeoutMs: Number(rawShell?.timeoutMs ?? 120_000),
  }
  const mcp = {
    enabled: merged?.mcp?.enabled !== false,
    allow: Array.isArray(merged?.mcp?.allow) ? (merged.mcp.allow as string[]) : [],
    servers: (merged?.mcp?.servers ?? {}) as Record<string, any>,
  }
  const acp = {
    maxMessageBytes: Number(merged?.acp?.maxMessageBytes ?? 8 * 1024 * 1024),
    notificationQueue: Number(merged?.acp?.notificationQueue ?? 10_000),
    permissionTimeoutMs: Number(merged?.acp?.permissionTimeoutMs ?? 0),
  }
  const models = Object.entries(merged?.providers ?? {}).flatMap(([providerID, provider]: [string, any]) =>
    Object.entries(provider?.models ?? {}).map(([id, model]: [string, any]) => ({
      providerID,
      id,
      name: model?.name ?? model?.modelID ?? id,
      variants: Array.isArray(model?.variants) ? model.variants : undefined,
    })),
  )
  const compaction = rawCompaction
    ? {
        ...(rawCompaction.auto === undefined ? { auto: true } : { auto: rawCompaction.auto }),
        ...(rawCompaction.background === undefined ? {} : { background: rawCompaction.background }),
        ...(rawCompaction.keepTokens === undefined && rawCompaction.keep?.tokens === undefined
          ? {}
          : { keep: { tokens: rawCompaction.keepTokens ?? rawCompaction.keep.tokens } }),
        ...(rawCompaction.buffer !== undefined
          ? { buffer: rawCompaction.buffer }
          : rawCompaction.hard !== undefined && modelContext?.context
            ? { buffer: Math.max(1, Math.round(modelContext.context * (1 - rawCompaction.hard))) }
            : {}),
      }
    : undefined

  return {
    content,
    file,
    databasePath,
    logLevel,
    logFormat,
    logRedact,
    logFile,
    codemode,
    codemodeAgents,
    web,
    profile,
    model: selectedModel,
    modelContext,
    compaction,
    toolOutput,
    shell,
    mcp,
    models,
    acp,
  }
}

export function ensureParent(path: string): void {
  const parent = dirname(path)
  mkdirSync(parent, { recursive: true, mode: 0o700 })
  try {
    chmodSync(parent, 0o700)
  } catch {
    // Best effort on filesystems without POSIX modes.
  }
}

export function stateDirectory(): string {
  return join(stateHome(), "harsnake")
}

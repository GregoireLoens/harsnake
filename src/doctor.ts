import { spawnSync } from "node:child_process"
import { existsSync } from "node:fs"
import type { LoadedConfig } from "./config.js"

export function doctor(config: LoadedConfig) {
  const ripgrep = spawnSync("rg", ["--version"], { encoding: "utf8" })
  return {
    version: "0.1.0",
    node: process.version,
    platform: process.platform,
    configFile: config.file ?? null,
    database: config.databasePath,
    databaseExists: existsSync(config.databasePath),
    profile: config.profile,
    codemode: config.codemode,
    web: config.web,
    models: config.models.map((model) => `${model.providerID}/${model.id}`),
    ripgrep: ripgrep.status === 0,
    stdoutReservedForAcp: true,
  }
}

export function debug(config: LoadedConfig, topic: string) {
  if (topic === "config") {
    return {
      file: config.file ?? null,
      database: config.databasePath,
      logLevel: config.logLevel,
      logFormat: config.logFormat,
      logFile: config.logFile ?? null,
      profile: config.profile,
      codemode: config.codemode,
      codemodeAgents: config.codemodeAgents,
      web: config.web,
      models: config.models.map((model) => `${model.providerID}/${model.id}`),
      mcp: { enabled: config.mcp.enabled, allow: config.mcp.allow, servers: Object.keys(config.mcp.servers) },
    }
  }
  if (topic === "db") {
    return { path: config.databasePath, exists: existsSync(config.databasePath) }
  }
  if (topic === "tokens") {
    return { error: "tokens require a running session; use the ACP _meta[harsnake/usage] response" }
  }
  return { error: `unknown debug topic: ${topic}` }
}

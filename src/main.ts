import { loadConfig } from "./config.js"
import { CoreHost } from "./host.js"
import { Logger } from "./logger.js"
import { AcpServer } from "./acp/server.js"
import { debug, doctor } from "./doctor.js"

const VERSION = "0.1.0"

// Core and its dependencies use console.log by default. stdout is reserved for ACP.
console.log = (...args: unknown[]) => console.error(...args)
console.info = (...args: unknown[]) => console.error(...args)
console.debug = (...args: unknown[]) => console.error(...args)

const USAGE = `Usage: harsnake acp [--config <path>] [--log-level <level>] [--model <provider/model>]
       harsnake doctor [--config <path>]
       harsnake debug <config|db|tokens> [--config <path>]
       harsnake --version

Options:
  --config <path>       JSONC configuration file
  --log-level <level>   error, warn, info, debug or trace
  --model <ref>         provider/model override
`

async function main(): Promise<void> {
  const args = process.argv.slice(2)
  const value = (flag: string): string | undefined => {
    const index = args.indexOf(flag)
    return index >= 0 ? args[index + 1] : undefined
  }

  if (args.includes("--help") || args.includes("-h")) {
    process.stdout.write(USAGE)
    return
  }

  if (args.includes("--version") || args.includes("-v")) {
    process.stdout.write(`harsnake ${VERSION}\n`)
    return
  }

  const configPath = value("--config")
  const logLevel = value("--log-level")
  const model = value("--model")
  if (configPath) process.env.HARSNAKE_CONFIG = configPath
  if (logLevel) process.env.HARSNAKE_LOG_LEVEL = logLevel
  if (model) process.env.HARSNAKE_MODEL = model

  const values = new Set([configPath, logLevel, model].filter(Boolean))
  const command = args.find((arg) => !arg.startsWith("-") && !values.has(arg))
  if (command === "doctor") {
    process.stdout.write(JSON.stringify(doctor(loadConfig()), null, 2) + "\n")
    return
  }
  if (command === "debug") {
    const topic = args.find((arg, index) => index > args.indexOf("debug") && !arg.startsWith("-") && !values.has(arg))
    process.stdout.write(JSON.stringify(debug(loadConfig(), topic ?? ""), null, 2) + "\n")
    return
  }
  if (command !== "acp") {
    process.stderr.write(USAGE)
    process.exitCode = 1
    return
  }

  const config = loadConfig()
  const log = new Logger({
    level: config.logLevel,
    format: config.logFormat,
    redact: config.logRedact,
    file: config.logFile,
  })
  const host = await CoreHost.create({ config, log })
  const server = new AcpServer(host, log, config.acp)

  let closing = false
  const shutdown = async (code = 0) => {
    if (closing) return
    closing = true
    try {
      await host.close()
    } finally {
      process.exit(code)
    }
  }

  process.once("SIGINT", () => void shutdown(130))
  process.once("SIGTERM", () => void shutdown(143))

  try {
    await server.run()
    await shutdown(0)
  } catch (error) {
    log.error("fatal", { error: String(error), stack: (error as any)?.stack })
    await shutdown(1)
  }
}

void main()

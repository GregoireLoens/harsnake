import { loadConfig } from "./config.js"
import { CoreHost } from "./host.js"
import { Logger } from "./logger.js"
import { AcpServer } from "./acp/server.js"

const VERSION = "0.1.0"

// Core and its dependencies use console.log by default. stdout is reserved for ACP.
console.log = (...args: unknown[]) => console.error(...args)
console.info = (...args: unknown[]) => console.error(...args)
console.debug = (...args: unknown[]) => console.error(...args)

async function main(): Promise<void> {
  const args = process.argv.slice(2)

  if (args.includes("--version") || args.includes("-v")) {
    process.stdout.write(`harsnake ${VERSION}\n`)
    return
  }

  const configIndex = args.findIndex((arg) => arg === "--config")
  if (configIndex >= 0 && args[configIndex + 1]) {
    process.env.HARSNAKE_CONFIG = args[configIndex + 1]
  }

  const command = args.find((arg) => !arg.startsWith("-") && arg !== process.env.HARSNAKE_CONFIG)
  if (command !== "acp") {
    process.stderr.write("Usage: harsnake acp [--config <path>]\n")
    process.exitCode = 1
    return
  }

  const config = loadConfig()
  const log = new Logger({ level: config.logLevel, format: config.logFormat })
  const host = await CoreHost.create({ config, log })
  const server = new AcpServer(host, log)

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

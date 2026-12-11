import type { LoadedConfig } from "./config.js"

const levels = { error: 0, warn: 1, info: 2, debug: 3, trace: 4 } as const

export class Logger {
  private readonly level: number
  private readonly format: LoadedConfig["logFormat"]

  constructor(options: { level: LoadedConfig["logLevel"]; format: LoadedConfig["logFormat"] }) {
    this.level = levels[options.level] ?? levels.info
    this.format = options.format
  }

  private write(level: keyof typeof levels, message: string, fields?: Record<string, unknown>): void {
    if (levels[level] > this.level) return
    const time = new Date().toISOString()
    if (this.format === "json") {
      process.stderr.write(`${JSON.stringify({ time, level, message, ...fields })}\n`)
      return
    }
    const suffix = fields && Object.keys(fields).length > 0 ? ` ${JSON.stringify(fields)}` : ""
    process.stderr.write(`${time} ${level.toUpperCase()} ${message}${suffix}\n`)
  }

  error(message: string, fields?: Record<string, unknown>) {
    this.write("error", message, fields)
  }
  warn(message: string, fields?: Record<string, unknown>) {
    this.write("warn", message, fields)
  }
  info(message: string, fields?: Record<string, unknown>) {
    this.write("info", message, fields)
  }
  debug(message: string, fields?: Record<string, unknown>) {
    this.write("debug", message, fields)
  }
  trace(message: string, fields?: Record<string, unknown>) {
    this.write("trace", message, fields)
  }
}

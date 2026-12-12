import { appendFileSync, existsSync, mkdirSync, renameSync, statSync } from "node:fs"
import { dirname } from "node:path"
import type { LoadedConfig } from "./config.js"

const levels = { error: 0, warn: 1, info: 2, debug: 3, trace: 4 } as const
const SECRET = /authorization|api[-_]?key|token|password|secret|key/i
const MAX_FILE_BYTES = 10 * 1024 * 1024
const MAX_FILES = 5

function redact(value: any, seen = new WeakSet<object>()): any {
  if (value === null || typeof value !== "object") return value
  if (seen.has(value)) return "[circular]"
  seen.add(value)
  if (Array.isArray(value)) return value.map((item) => redact(item, seen))
  const output: Record<string, any> = {}
  for (const [key, item] of Object.entries(value)) {
    output[key] = SECRET.test(key) ? "[redacted]" : redact(item, seen)
  }
  return output
}

export class Logger {
  private readonly level: number
  private readonly format: LoadedConfig["logFormat"]
  private readonly redactFields: boolean
  private readonly file?: string

  constructor(options: {
    level: LoadedConfig["logLevel"]
    format: LoadedConfig["logFormat"]
    redact?: boolean
    file?: string
  }) {
    this.level = levels[options.level] ?? levels.info
    this.format = options.format
    this.redactFields = options.redact !== false
    this.file = options.file
  }

  private rotate() {
    if (!this.file || !existsSync(this.file)) return
    try {
      if (statSync(this.file).size < MAX_FILE_BYTES) return
      for (let index = MAX_FILES - 1; index >= 1; index--) {
        const source = `${this.file}.${index}`
        if (existsSync(source)) renameSync(source, `${this.file}.${index + 1}`)
      }
      renameSync(this.file, `${this.file}.1`)
    } catch {
      // Logging must never take the agent down.
    }
  }

  private write(level: keyof typeof levels, message: string, fields?: Record<string, unknown>) {
    if (levels[level] > this.level) return
    const safe = fields && this.redactFields ? redact(fields) : fields
    const time = new Date().toISOString()
    const line =
      this.format === "json"
        ? `${JSON.stringify({ time, level, message, ...safe })}\n`
        : `${time} ${level.toUpperCase()} ${message}${safe && Object.keys(safe).length > 0 ? ` ${JSON.stringify(safe)}` : ""}\n`
    process.stderr.write(line)
    if (this.file) {
      try {
        mkdirSync(dirname(this.file), { recursive: true })
        this.rotate()
        appendFileSync(this.file, line)
      } catch {
        // Logging must never take the agent down.
      }
    }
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

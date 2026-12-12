import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdtempSync, readFileSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { Logger } from "../src/logger.js"

test("logger redacts secrets and writes the optional log file", () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-logger-"))
  const file = join(dir, "harsnake.log")
  try {
    const log = new Logger({ level: "info", format: "json", redact: true, file })
    log.info("test event", {
      authorization: "Bearer very-secret",
      nested: { apiKey: "also-secret", value: "visible" },
      token: "token-value",
    })
    const output = readFileSync(file, "utf8")
    assert.doesNotMatch(output, /very-secret|also-secret|token-value/)
    assert.match(output, /\[redacted\]/)
    assert.match(output, /visible/)
    assert.match(output, /test event/)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

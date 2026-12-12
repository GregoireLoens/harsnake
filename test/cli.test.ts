import { test } from "node:test"
import assert from "node:assert/strict"
import { execFileSync, spawn } from "node:child_process"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"

const node = process.execPath
const main = join(process.cwd(), "src/main.ts")

test("CLI exposes version and help without polluting ACP stdout", () => {
  const version = execFileSync(node, ["--import", "tsx", main, "--version"], { encoding: "utf8" })
  assert.equal(version.trim(), "harsnake 0.1.0")
  const help = execFileSync(node, ["--import", "tsx", main, "--help"], { encoding: "utf8" })
  assert.match(help, /Usage: harsnake acp/)
  assert.match(help, /--log-level/)
  assert.match(help, /--model/)
})

test("ACP exits cleanly on stdin EOF", async () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-cli-"))
  const child = spawn(node, ["--import", "tsx", main, "acp", "--log-level", "info"], {
    cwd: process.cwd(),
    env: { ...process.env, HARSNAKE_DB: join(dir, "harsnake.db") },
    stdio: ["pipe", "ignore", "ignore"],
  })
  try {
    child.stdin.end()
    const code = await new Promise<number | null>((resolve) => child.once("exit", (value) => resolve(value)))
    assert.equal(code, 0)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test("ACP exits cleanly on SIGTERM", async () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-cli-sig-"))
  const child = spawn(node, ["--import", "tsx", main, "acp", "--log-level", "info"], {
    cwd: process.cwd(),
    env: { ...process.env, HARSNAKE_DB: join(dir, "harsnake.db") },
    stdio: ["pipe", "ignore", "pipe"],
  })
  try {
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, 5000)
      child.stderr?.on("data", (chunk) => {
        if (String(chunk).includes("acp connected")) {
          clearTimeout(timer)
          resolve()
        }
      })
    })
    child.kill("SIGTERM")
    const code = await new Promise<number | null>((resolve) => child.once("exit", (value) => resolve(value)))
    assert.equal(code, 143)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test("doctor and debug commands expose diagnostics without secrets", () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-doctor-"))
  const db = join(dir, "harsnake.db")
  const env = {
    ...process.env,
    HARSNAKE_DB: db,
    HARSNAKE_CONFIG_CONTENT: JSON.stringify({ providers: { local: { apiKey: "secret", models: {} } } }),
  }
  try {
    const report = JSON.parse(
      execFileSync(node, ["--import", "tsx", main, "doctor"], { encoding: "utf8", env }),
    )
    assert.equal(report.database, db)
    assert.equal(report.stdoutReservedForAcp, true)
    const config = JSON.parse(
      execFileSync(node, ["--import", "tsx", main, "debug", "config"], { encoding: "utf8", env }),
    )
    assert.equal(config.database, db)
    assert.doesNotMatch(JSON.stringify(config), /secret/)
    const database = JSON.parse(
      execFileSync(node, ["--import", "tsx", main, "debug", "db"], { encoding: "utf8", env }),
    )
    assert.equal(database.path, db)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdtempSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { loadConfig } from "../src/config"

test("config files merge and inline content has highest precedence", () => {
  const dir = mkdtempSync(join(tmpdir(), "harsnake-config-"))
  const file = join(dir, "config.jsonc")
  writeFileSync(
    file,
    `{
      // base
      "model": "base/model",
      "providers": { "base": { "name": "Base", "models": { "m": { "modelID": "m" } } } },
      "permissions": [{ "action": "read", "resource": "*", "effect": "allow" }]
    }`,
  )
  const previousFile = process.env.HARSNAKE_CONFIG
  const previousInline = process.env.HARSNAKE_CONFIG_CONTENT
  process.env.HARSNAKE_CONFIG = file
  process.env.HARSNAKE_CONFIG_CONTENT = `{
    "model": "inline/model",
    "providers": { "inline": { "name": "Inline", "models": { "n": { "modelID": "n" } } } }
  }`
  try {
    const loaded = loadConfig()
    assert.equal(loaded.file, file)
    const parsed = JSON.parse(loaded.content!)
    assert.equal(parsed.model, "inline/model")
    assert.equal(parsed.providers.base.name, "Base")
    assert.equal(parsed.providers.inline.name, "Inline")
    assert.equal(parsed.permissions.length, 1)
  } finally {
    if (previousFile === undefined) delete process.env.HARSNAKE_CONFIG
    else process.env.HARSNAKE_CONFIG = previousFile
    if (previousInline === undefined) delete process.env.HARSNAKE_CONFIG_CONTENT
    else process.env.HARSNAKE_CONFIG_CONTENT = previousInline
    rmSync(dir, { recursive: true, force: true })
  }
})

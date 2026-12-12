import { test } from "node:test"
import assert from "node:assert/strict"
import { mkdtempSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { coreConfigContent, loadConfig } from "../src/config"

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

test("core config maps codemode and compaction settings", () => {
  const loaded = loadConfig()
  const content = JSON.parse(
    coreConfigContent({
      ...loaded,
      content: JSON.stringify({ model: "local/qwen" }),
      codemode: true,
      codemodeAgents: true,
      compaction: { auto: true, keep: { tokens: 2000 }, buffer: 4915 },
    })!,
  )
  assert.equal(content.experimental.full_codemode, true)
  assert.equal(content.experimental.codemode_repl, true)
  assert.equal(content.experimental.codemode_agents, true)
  assert.deepEqual(content.compaction, { auto: true, keep: { tokens: 2000 }, buffer: 4915 })
})

test("config parses model context, compaction, tool output and shell limits", () => {
  const previous = process.env.HARSNAKE_CONFIG_CONTENT
  process.env.HARSNAKE_CONFIG_CONTENT = JSON.stringify({
    model: "local/qwen",
    providers: {
      local: {
        models: {
          qwen: { limit: { context: 32768, output: 4096 } },
        },
      },
    },
    context: {
      compaction: { keepTokens: 2000, hard: 0.85 },
      toolOutputMax: 1500,
    },
    tools: {
      shell: { mode: "local", maxOutputChars: 1234, timeoutMs: 5000 },
    },
  })
  try {
    const loaded = loadConfig()
    assert.deepEqual(loaded.modelContext, { context: 32768, output: 4096 })
    assert.deepEqual(loaded.compaction, { auto: true, keep: { tokens: 2000 }, buffer: 4915 })
    assert.deepEqual(loaded.toolOutput, { maxBytes: 5250 })
    assert.deepEqual(loaded.shell, { mode: "local", maxOutputChars: 1234, timeoutMs: 5000 })
    const content = JSON.parse(coreConfigContent(loaded)!)
    assert.deepEqual(content.compaction, { auto: true, keep: { tokens: 2000 }, buffer: 4915 })
    assert.deepEqual(content.tool_output, { max_bytes: 5250 })
  } finally {
    if (previous === undefined) delete process.env.HARSNAKE_CONFIG_CONTENT
    else process.env.HARSNAKE_CONFIG_CONTENT = previous
  }
})

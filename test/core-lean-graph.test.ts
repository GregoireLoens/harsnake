import assert from "node:assert/strict"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import test from "node:test"
import { Effect } from "effect"
import { Artifact } from "@opencode/core/artifact"
import { Generate } from "@opencode/core/generate"
import { WebSearch } from "@opencode/core/websearch"
import { CoreHost } from "../src/host.js"
import { Logger } from "../src/logger.js"
import type { LoadedConfig } from "../src/config.js"
import { fakeProvider, providerConfig, textStream } from "./helpers.js"

test("core-lean replaces optional location nodes at runtime", async () => {
  const directory = mkdtempSync(join(tmpdir(), "harsnake-lean-graph-"))
  const provider = await fakeProvider(() => ({ body: textStream("lean graph ok") }))
  const config: LoadedConfig = {
    content: JSON.stringify({
      ...providerConfig(provider.url, { core: { profile: "lean" } }),
    }),
    file: undefined,
    databasePath: join(directory, "harsnake.db"),
    logLevel: "error",
    logFormat: "text",
    logRedact: true,
    codemode: false,
    codemodeAgents: false,
    web: false,
    profile: "lean",
    mcp: { enabled: true, allow: [], servers: {} },
    models: [],
    acp: { maxMessageBytes: 8 * 1024 * 1024, notificationQueue: 10_000, permissionTimeoutMs: 0 },
  }
  const host = await CoreHost.create({ config, log: new Logger({ level: "error", format: "text" }) })
  try {
    const session = await host.createSession({
      cwd: directory,
      model: { providerID: "local", id: "qwen" },
    })
    await host.prompt(session.id, "hi")
    const runtime = (host as any).runtime
    const instances = (host as any).instances
    const provide = (service: any) =>
      runtime.runPromise(instances.provide(session)(Effect.map(service, (value: any) => ({ value }))))

    const artifact = (await provide(Artifact.Service)).value
    assert.equal(await runtime.runPromise(artifact.enabled()), false)
    assert.deepEqual(await runtime.runPromise(artifact.list()), [])

    const websearch = (await provide(WebSearch.Service)).value
    assert.equal(await runtime.runPromise(websearch.available()), false)

    const generate = (await provide(Generate.Service)).value
    await assert.rejects(
      () =>
        runtime.runPromise(
          generate.text({
            model: { providerID: "local", id: "qwen" },
            prompt: "not used",
          }),
        ),
      /not implemented|unimplemented/i,
    )
  } finally {
    await host.close()
    await provider.close()
    rmSync(directory, { recursive: true, force: true })
  }
})

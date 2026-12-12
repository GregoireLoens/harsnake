import { Effect, Exit, Fiber, Layer, Logger as EffectLogger, ManagedRuntime, References, Scope, Stream } from "effect"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Session } from "@opencode/core/session"
import { Bus } from "@opencode/core/bus"
import { Config } from "@opencode/core/config"
import { Database } from "@opencode/core/database/database"
import { App } from "@opencode/core/app"
import { Watcher } from "@opencode/core/filesystem/watcher"
import { FileWatch } from "@opencode/core/filesystem/file-watch"
import { Service as InstanceService } from "@opencode/core/instance"
import { Instance as InstanceNode } from "@opencode/core/instance"
import { Permission } from "@opencode/core/permission"
import { Service as ToolService } from "@opencode/core/tool"
import { Service as McpService } from "@opencode/core/mcp/index"
import { makeShellTool } from "./tools/shell.js"
import { makeMcpTool } from "./tools/mcp.js"
import { leanReplacements } from "./core/lean.js"
import type { LoadedConfig } from "./config.js"
import { ensureParent } from "./config.js"
import type { Logger } from "./logger.js"

export type CreateSessionInput = {
  cwd: string
  title?: string
  model?: { providerID: string; id: string; variant?: string }
  agent?: string
}

/**
 * Core resolves Code Mode from its experimental flags. Harsnake's `codemode.enabled`
 * switch maps to full Code Mode: `path`/`Bun` globals plus the persistent REPL.
 * User `experimental` keys are preserved; the Harsnake switch wins for these two.
 */
function coreConfigContent(config: LoadedConfig): string | undefined {
  if (!config.codemode) return config.content
  const parsed = config.content ? JSON.parse(config.content) : {}
  parsed.experimental = {
    ...(parsed.experimental ?? {}),
    full_codemode: true,
    codemode_repl: true,
    ...(config.codemodeAgents ? { codemode_agents: true } : {}),
  }
  return JSON.stringify(parsed)
}

export class CoreHost {
  private constructor(
    private readonly runtime: ManagedRuntime.ManagedRuntime<any, any>,
    private readonly session: any,
    private readonly bus: any,
    private readonly instances: any,
    private readonly scope: Scope.Closeable,
    private readonly codemode: boolean,
    private readonly web: boolean,
    private readonly profile: "lean" | "full",
    private readonly log: Logger,
  ) {}

  static async create(options: { config: LoadedConfig; log: Logger }): Promise<CoreHost> {
    ensureParent(options.config.databasePath)

    const graph = LayerNode.group([Session.node, Bus.node, InstanceNode.node])
    const layer = AppNodeBuilder.build(
      graph,
      [
        Database.node.replace(Database.configured({ path: options.config.databasePath })),
        Bus.node.replace(Bus.configured({ persist: true })),
        App.node.replace(App.configured({ version: "0.1.0", channel: "local" })),
        Config.node.replace(
          Config.configured({
            content: coreConfigContent(options.config),
            global: false,
            project: false,
            claude: false,
          }),
        ),
        ...(options.config.profile === "lean"
          ? [
              Watcher.node.replace(Watcher.configured({ enabled: false })),
              FileWatch.node.replace(FileWatch.configured({ enabled: false })),
            ]
          : []),
      ],
      options.config.profile === "lean" ? leanReplacements : [],
    )

    const runtime = ManagedRuntime.make(
      (layer as Layer.Layer<any, any, never>).pipe(
        Layer.provide(
          Layer.merge(
            Layer.succeed(EffectLogger.LogToStderr, true),
            Layer.succeed(References.MinimumLogLevel, "Error"),
          ),
        ),
      ) as Layer.Layer<any, any, never>,
    )
    const session = await runtime.runPromise(Session.Service)
    const bus = await runtime.runPromise(Bus.Service)
    const instances = await runtime.runPromise(InstanceService)
    const scope = await Effect.runPromise(Scope.make())
    options.log.info("core host ready", { database: options.config.databasePath, profile: options.config.profile })
    return new CoreHost(
      runtime,
      session,
      bus,
      instances,
      scope,
      options.config.codemode,
      options.config.web,
      options.config.profile,
      options.log,
    )
  }

  async createSession(input: CreateSessionInput): Promise<any> {
    const info: any = await this.runtime.runPromise(
      this.session.create({
        location: { directory: input.cwd },
        title: input.title,
        model: input.model,
        agent: input.agent,
        permissions: this.codemode ? undefined : [{ action: "execute", resource: "*", effect: "deny" }],
      }),
    )
    this.log.info("session created", { sessionID: info.id, cwd: input.cwd })
    return info
  }

  async prompt(sessionID: string, text: string, files?: any[]): Promise<void> {
    await this.runtime.runPromise(this.session.prompt({ sessionID, text, files }))
  }

  async wait(sessionID: string): Promise<void> {
    await this.runtime.runPromise(this.session.wait(sessionID))
  }

  async interrupt(sessionID: string): Promise<boolean> {
    return await this.runtime.runPromise(this.session.interrupt(sessionID))
  }

  async get(sessionID: string): Promise<any | undefined> {
    return await this.runtime.runPromise(
      this.session.get(sessionID).pipe(Effect.catch(() => Effect.succeed(undefined))),
    )
  }

  async messages(sessionID: string): Promise<any[]> {
    return await this.runtime.runPromise(this.session.messages({ sessionID }))
  }

  async list(input: { directory?: string; limit?: number }): Promise<any> {
    return await this.runtime.runPromise(this.session.list(input))
  }

  async fork(sessionID: string, before?: string): Promise<any> {
    return await this.runtime.runPromise(this.session.fork({ sessionID, before }))
  }

  async remove(sessionID: string): Promise<void> {
    await this.runtime.runPromise(this.session.remove(sessionID))
  }

  async rename(sessionID: string, title: string): Promise<void> {
    await this.runtime.runPromise(this.session.rename({ sessionID, title }))
  }

  async switchAgent(sessionID: string, agent: string): Promise<void> {
    await this.runtime.runPromise(this.session.switchAgent({ sessionID, agent }))
  }

  async switchModel(sessionID: string, model: { providerID: string; id: string; variant?: string }): Promise<void> {
    await this.runtime.runPromise(this.session.switchModel({ sessionID, model }))
  }

  async installShell(session: any, client: any, terminal = true): Promise<void> {
    const log = this.log
    const codemode = this.codemode
    const web = this.web
    const lean = this.profile === "lean"
    const effect = Effect.gen(function* () {
      const tools = yield* ToolService
      for (let attempt = 0; attempt < 40; attempt++) {
        if ((yield* tools.list()).some((tool: any) => tool.name === "read")) break
        yield* Effect.sleep("50 millis")
      }
      const keep = new Set(["read", "write", "edit", "glob", "grep", "shell", "mcp", "subagent", "skill"])
      if (web) keep.add("webfetch")
      yield* tools.transform((editor: any) => {
        for (const tool of editor.list()) {
          if (tool.name === "webfetch" && !web) {
            editor.remove(tool.id)
            continue
          }
          const duplicate = tool.name === "read" && tool.id !== "read"
          if (lean && (!keep.has(tool.name) || duplicate)) {
            editor.remove(tool.id)
            continue
          }
          if (lean && !codemode && ["read", "write", "edit", "glob", "grep"].includes(tool.name)) {
            const { id, ...info } = tool
            editor.remove(id)
            editor.add({ ...info, options: { ...(info.options ?? {}), codemode: false } })
          }
        }
        const existing = editor.list().find((tool: any) => tool.name === "shell")
        if (existing) editor.remove(existing.id)
        editor.add(makeShellTool(client, { codemode, terminal }))
        log.debug("mvp tools installed", {
          profile: lean ? "lean" : "full",
          codemode,
          web,
          tools: editor.list().map((tool: any) => tool.name),
        })
      })
    })
    await this.runtime.runPromise(Effect.provideService(Scope.Scope, this.scope)(this.instances.provide(session)(effect)) as any)
    this.log.info("shell tool installed", { sessionID: session.id })
  }

  async installMcp(session: any, servers: any[]): Promise<void> {
    if (!Array.isArray(servers) || servers.length === 0) return
    const log = this.log
    const codemode = this.codemode
    const effect = Effect.gen(function* () {
      const mcp = yield* McpService
      const tools = yield* ToolService
      for (const server of servers) {
        if (!server?.name) continue
        const config =
          server.command
            ? {
                type: "local" as const,
                command: [server.command, ...(server.args ?? [])],
                environment: Object.fromEntries((server.env ?? []).map((entry: any) => [entry.name, entry.value])),
              }
            : {
                type: "remote" as const,
                url: server.url,
                headers: Object.fromEntries((server.headers ?? []).map((entry: any) => [entry.name, entry.value])),
              }
        yield* mcp.add(server.name, config as any).pipe(Effect.catch(() => Effect.void))
        yield* mcp.connect(server.name).pipe(Effect.catch(() => Effect.void))
      }
      yield* mcp.awaitStartup().pipe(Effect.catch(() => Effect.void))
      yield* Effect.sleep("1000 millis")
      const discovered = yield* mcp.tools()
      const direct = new Set(discovered.flatMap((tool: any) => [tool.name, `${tool.server}_${tool.name}`]))
      yield* tools.transform((editor: any) => {
        for (const tool of editor.list()) {
          if (tool.name === "mcp" || direct.has(tool.name)) editor.remove(tool.id)
        }
        editor.add(makeMcpTool(mcp, { codemode }))
      })
      log.debug("mcp gateway installed", { tools: discovered.length })
    })
    await this.runtime.runPromise(Effect.provideService(Scope.Scope, this.scope)(this.instances.provide(session)(effect)) as any)
    this.log.info("mcp servers installed", { sessionID: session.id, count: servers.length })
  }

  async permissionReply(
    session: any,
    requestID: string,
    reply: "once" | "always" | "reject",
    message?: string,
  ): Promise<void> {
    const effect = Effect.gen(function* () {
      const permission = yield* Permission.Service
      yield* permission.reply({ requestID, reply, message } as any)
    })
    await this.runtime.runPromise(Effect.provideService(Scope.Scope, this.scope)(this.instances.provide(session)(effect)) as any)
  }

  subscribe(listener: (event: any) => Effect.Effect<void, never, never>): () => Promise<void> {
    const fiber = this.runtime.runFork(Stream.runForEach(this.bus.subscribe(), listener) as any)
    return async () => {
      await this.runtime.runPromise(Fiber.interrupt(fiber))
    }
  }

  async close(): Promise<void> {
    await this.runtime.runPromise(Scope.close(this.scope, Exit.void))
    await this.runtime.dispose()
  }
}

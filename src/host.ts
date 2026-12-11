import { Effect, Fiber, Layer, Logger as EffectLogger, ManagedRuntime, References, Stream } from "effect"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Session } from "@opencode/core/session"
import { Bus } from "@opencode/core/bus"
import { Config } from "@opencode/core/config"
import { Database } from "@opencode/core/database/database"
import { App } from "@opencode/core/app"
import { Service as InstanceService } from "@opencode/core/instance"
import { Instance as InstanceNode } from "@opencode/core/instance"
import { Permission } from "@opencode/core/permission"
import { Service as ToolService } from "@opencode/core/tool"
import { Service as McpService } from "@opencode/core/mcp/index"
import { makeShellTool } from "./tools/shell.js"
import type { LoadedConfig } from "./config.js"
import { ensureParent } from "./config.js"
import type { Logger } from "./logger.js"

export type CreateSessionInput = {
  cwd: string
  title?: string
  model?: { providerID: string; id: string; variant?: string }
  agent?: string
}

export class CoreHost {
  private constructor(
    private readonly runtime: ManagedRuntime.ManagedRuntime<any, any>,
    private readonly session: any,
    private readonly bus: any,
    private readonly instances: any,
    private readonly log: Logger,
  ) {}

  static async create(options: { config: LoadedConfig; log: Logger }): Promise<CoreHost> {
    ensureParent(options.config.databasePath)

    const graph = LayerNode.group([Session.node, Bus.node, InstanceNode.node])
    const layer = AppNodeBuilder.build(graph, [
      Database.node.replace(Database.configured({ path: options.config.databasePath })),
      Bus.node.replace(Bus.configured({ persist: true })),
      App.node.replace(App.configured({ version: "0.1.0", channel: "local" })),
      Config.node.replace(
        Config.configured({
          content: options.config.content,
          global: false,
          project: false,
          claude: false,
        }),
      ),
    ])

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
    options.log.info("core host ready", { database: options.config.databasePath })
    return new CoreHost(runtime, session, bus, instances, options.log)
  }

  async createSession(input: CreateSessionInput): Promise<any> {
    const info: any = await this.runtime.runPromise(
      this.session.create({
        location: { directory: input.cwd },
        title: input.title,
        model: input.model,
        agent: input.agent,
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

  async fork(sessionID: string): Promise<any> {
    return await this.runtime.runPromise(this.session.fork({ sessionID }))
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

  async installShell(session: any, client: any): Promise<void> {
    const effect = Effect.gen(function* () {
      const tools = yield* ToolService
      yield* tools.transform((editor: any) => {
        const existing = editor.list().find((tool: any) => tool.name === "shell")
        if (existing) editor.remove(existing.id)
        editor.add(makeShellTool(client))
      })
    })
    await this.runtime.runPromise(Effect.scoped(this.instances.provide(session)(effect)) as any)
    this.log.info("shell tool installed", { sessionID: session.id })
  }

  async installMcp(session: any, servers: any[]): Promise<void> {
    if (!Array.isArray(servers) || servers.length === 0) return
    const log = this.log
    const effect = Effect.gen(function* () {
      const mcp = yield* McpService
      for (const server of servers) {
        if (!server?.name) continue
        const config =
          server.command
            ? {
                type: "local" as const,
                command: [server.command, ...(server.args ?? [])],
                environment: Object.fromEntries((server.env ?? []).map((entry: any) => [entry.name, entry.value])),
                codemode: false,
              }
            : {
                type: "remote" as const,
                url: server.url,
                headers: Object.fromEntries((server.headers ?? []).map((entry: any) => [entry.name, entry.value])),
                codemode: false,
              }
        yield* mcp.add(server.name, config as any).pipe(Effect.catch(() => Effect.void))
        yield* mcp.connect(server.name).pipe(Effect.catch(() => Effect.void))
      }
      yield* mcp.awaitStartup().pipe(Effect.catch(() => Effect.void))
      yield* Effect.sleep("200 millis")
    })
    await this.runtime.runPromise(Effect.scoped(this.instances.provide(session)(effect)) as any)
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
    await this.runtime.runPromise(Effect.scoped(this.instances.provide(session)(effect)) as any)
  }

  subscribe(listener: (event: any) => Effect.Effect<void, never, never>): () => Promise<void> {
    const fiber = this.runtime.runFork(Stream.runForEach(this.bus.subscribe(), listener) as any)
    return async () => {
      await this.runtime.runPromise(Fiber.interrupt(fiber))
    }
  }

  async close(): Promise<void> {
    await this.runtime.dispose()
  }
}

import { chmodSync, existsSync, lstatSync, readFileSync, readdirSync, realpathSync } from "node:fs"
import { isAbsolute, relative, resolve } from "node:path"
import { Effect, Exit, Fiber, Layer, Logger as EffectLogger, ManagedRuntime, References, Scope, Stream } from "effect"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Session } from "@opencode/core/session"
import { SessionContextUsage } from "@opencode/core/session/context-usage"
import { Bus } from "@opencode/core/bus"
import { Config } from "@opencode/core/config"
import { Database } from "@opencode/core/database/database"
import { App } from "@opencode/core/app"
import { Watcher } from "@opencode/core/filesystem/watcher"
import { FileWatch } from "@opencode/core/filesystem/file-watch"
import { Service as InstanceService } from "@opencode/core/instance"
import { Instance as InstanceNode } from "@opencode/core/instance"
import { Permission } from "@opencode/core/permission"
import { Model } from "@opencode/core/model"
import { Service as SkillService } from "@opencode/core/skill"
import { Service as ToolService } from "@opencode/core/tool"
import { Service as McpService } from "@opencode/core/mcp/index"
import { makeShellTool } from "./tools/shell.js"
import { makeMcpTool } from "./tools/mcp.js"
import { leanReplacements } from "./core/lean.js"
import type { LoadedConfig } from "./config.js"
import { coreConfigContent, ensureParent } from "./config.js"
import type { Logger } from "./logger.js"



function parseSkillFile(text: string): { name?: string; description?: string; autoinvoke?: boolean; content: string } {
  const match = /^---\n([\s\S]*?)\n---\n?([\s\S]*)$/.exec(text)
  if (!match) return { content: text }
  const meta: Record<string, string> = {}
  for (const line of match[1].split("\n")) {
    const index = line.indexOf(":")
    if (index > 0) meta[line.slice(0, index).trim()] = line.slice(index + 1).trim()
  }
  return {
    name: meta.name,
    description: meta.description,
    autoinvoke: meta.autoinvoke === "true",
    content: match[2],
  }
}

function modelRef(model?: string): { providerID: string; id: string; variant?: string } | undefined {
  if (!model) return undefined
  const [providerID, tail] = model.split("/")
  const [id, variant] = (tail ?? "").split("#")
  if (!providerID || !id) return undefined
  return { providerID, id, variant }
}

function inside(root: string, target: string): boolean {
  const rel = relative(root, target)
  return rel === "" || (!rel.startsWith("..") && !isAbsolute(rel))
}

function wrapPathTool(tool: any, root: string) {
  const original = tool.execute
  return {
    ...tool,
    execute: (input: any, context: any) =>
      Effect.gen(function* () {
        const requested = input?.path
        if (typeof requested === "string") {
          try {
            const absolute = resolve(root, requested)
            if (lstatSync(absolute).isSymbolicLink()) {
              const real = realpathSync(absolute)
              if (!inside(root, real)) {
                const permission = yield* Permission.Service
                yield* permission.assert({
                  action: "external_directory",
                  resources: [real],
                  save: ["*"],
                  metadata: { path: requested, target: real },
                  ...Permission.invocation(context),
                })
              }
            }
          } catch {
            // Missing paths are handled by the underlying tool.
          }
        }
        return yield* original(input, context)
      }),
  }
}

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
    private readonly scope: Scope.Closeable,
    private readonly codemode: boolean,
    private readonly web: boolean,
    private readonly profile: "lean" | "full",
    private readonly defaultModel: { providerID: string; id: string; variant?: string } | undefined,
    private readonly modelContext: LoadedConfig["modelContext"],
    private readonly shell: LoadedConfig["shell"],
    private readonly mcpConfig: LoadedConfig["mcp"],
    private readonly configModels: LoadedConfig["models"],
    private readonly log: Logger,
  ) {}

  static async create(options: { config: LoadedConfig; log: Logger }): Promise<CoreHost> {
    ensureParent(options.config.databasePath)

    const graph = LayerNode.group([Session.node, Bus.node, InstanceNode.node, Database.node])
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
    for (const suffix of ["", "-wal", "-shm"]) {
      try {
        chmodSync(`${options.config.databasePath}${suffix}`, 0o600)
      } catch {
        // The file may not exist yet or the filesystem may not support modes.
      }
    }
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
      modelRef(options.config.model),
      options.config.modelContext,
      options.config.shell!,
      options.config.mcp,
      options.config.models,
      options.log,
    )
  }

  async createSession(input: CreateSessionInput): Promise<any> {
    const info: any = await this.runtime.runPromise(
      this.session.create({
        location: { directory: input.cwd },
        title: input.title,
        model: input.model ?? this.defaultModel,
        agent: input.agent,
        permissions: [
          ...(this.codemode ? [] : [{ action: "execute", resource: "*", effect: "deny" }]),
          { action: "external_directory", resource: "*", effect: "ask" },
        ],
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

  async compact(sessionID: string): Promise<void> {
    await this.runtime.runPromise(this.session.compact({ sessionID }))
    await this.wait(sessionID)
  }

  async get(sessionID: string): Promise<any | undefined> {
    return await this.runtime.runPromise(
      this.session.get(sessionID).pipe(Effect.catch(() => Effect.succeed(undefined))),
    )
  }

  async messages(sessionID: string): Promise<any[]> {
    return await this.runtime.runPromise(this.session.messages({ sessionID }))
  }

  contextBudget(): LoadedConfig["modelContext"] {
    return this.modelContext
  }

  async models(session: any): Promise<any[]> {
    const effect = Effect.gen(function* () {
      const model = yield* Model.Service
      return (yield* model.available(["chat"])).map((item: any) => ({
        providerID: item.providerID,
        id: item.id,
        name: item.name ?? item.id,
        variants: item.variants ?? [],
      }))
    })
    const models = await this.runtime
      .runPromise(
        Effect.provideService(Scope.Scope, this.scope)(this.instances.provide(session)(effect)) as any,
      )
      .catch(() => [] as any[])
    const merged = new Map<string, any>()
    for (const model of this.configModels) merged.set(`${model.providerID}/${model.id}`, model)
    for (const model of Array.isArray(models) ? models : []) {
      const key = `${model.providerID}/${model.id}`
      merged.set(key, { ...(merged.get(key) ?? {}), ...model })
    }
    return Array.from(merged.values())
  }

  async contextUsage(session: any): Promise<any | undefined> {
    const [usage, tools] = (await Promise.all([
      this.runtime
        .runPromise(SessionContextUsage.get({ sessionID: session.id, includeText: false, topItems: 20 }) as any)
        .catch((error) => {
          this.log.warn("context usage unavailable", { error: String(error) })
          return undefined
        }),
      this.runtime
        .runPromise(
          Effect.provideService(Scope.Scope, this.scope)(
            this.instances.provide(session)(
              Effect.gen(function* () {
                const tool = yield* ToolService
                return yield* tool.list()
              }),
            ) as any,
          ),
        )
        .catch(() => [] as any[]),
    ])) as [any, any[]]
    if (!usage) return undefined
    const toolTokens = Math.ceil(
      JSON.stringify(tools.map((tool: any) => ({ name: tool.name, description: tool.description, input: tool.input })))
        .length / 3.5,
    )
    return { ...usage, toolTokens }
  }

  async list(input: { directory?: string; limit?: number; cursor?: string }): Promise<any> {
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
    const shell = this.shell
    const lean = this.profile === "lean"
    const effect = Effect.gen(function* () {
      const tools = yield* ToolService
      for (let attempt = 0; attempt < 40; attempt++) {
        const names = new Set((yield* tools.list()).map((tool: any) => tool.name))
        if (names.has("read") && names.has("shell")) break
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
        for (const tool of editor.list()) {
          if (["read", "write", "edit"].includes(tool.name)) {
            const { id } = tool
            editor.remove(id)
            editor.add(wrapPathTool(tool, session.location?.directory ?? process.cwd()))
          }
        }
        const existing = editor.list().find((tool: any) => tool.name === "shell")
        if (existing) editor.remove(existing.id)
        editor.add(makeShellTool(client, { codemode, terminal, ...shell }))
        log.debug("mvp tools installed", {
          profile: lean ? "lean" : "full",
          codemode,
          web,
          tools: editor.list().map((tool: any) => tool.name),
        })
      })
      const skillsDir = resolve(session.location?.directory ?? process.cwd(), ".harsnake", "skills")
      if (existsSync(skillsDir)) {
        const found = readdirSync(skillsDir, { withFileTypes: true })
          .filter((entry) => entry.isDirectory())
          .flatMap((entry) => {
            const file = resolve(skillsDir, entry.name, "SKILL.md")
            if (!existsSync(file)) return []
            return [{ id: entry.name, file, ...parseSkillFile(readFileSync(file, "utf8")) }]
          })
        if (found.length > 0) {
          const skill = yield* SkillService
          yield* skill.transform((editor: any) => {
            for (const item of found) {
              if (editor.get(item.id)) continue
              editor.add({
                id: item.id,
                name: item.name ?? item.id,
                description: item.description,
                autoinvoke: item.autoinvoke,
                path: item.file,
                content: item.content,
              } as any)
            }
          })
        }
      }
    })
    await this.runtime.runPromise(Effect.provideService(Scope.Scope, this.scope)(this.instances.provide(session)(effect)) as any)
    this.log.info("shell tool installed", { sessionID: session.id })
  }

  async installMcp(session: any, servers: any[]): Promise<void> {
    if (!this.mcpConfig.enabled) return
    const log = this.log
    const codemode = this.codemode
    const allow = this.mcpConfig.allow
    const allowed = (name: string) =>
      allow.length === 0 ||
      allow.some(
        (pattern) =>
          pattern === "*" ||
          pattern === name ||
          pattern === `${name}.*` ||
          pattern.startsWith(`${name}.`) ||
          pattern.startsWith(`${name}/`),
      )
    const configured = new Map<string, any>()
    for (const [name, config] of Object.entries(this.mcpConfig.servers)) {
      if (config) configured.set(name, config)
    }
    for (const server of Array.isArray(servers) ? servers : []) {
      if (server?.name) configured.set(server.name, server)
    }
    if (configured.size === 0) return
    const full = this.profile === "full"
    const registered = Array.from(configured.entries())
      .filter(([name]) => allowed(name))
      .flatMap(([name, server]) => {
        const config = server.command
          ? {
              type: "local" as const,
              command: Array.isArray(server.command)
                ? server.command
                : [server.command, ...(server.args ?? [])],
              environment: Object.fromEntries(
                (Array.isArray(server.env)
                  ? server.env.map((entry: any) => [entry.name, entry.value])
                  : Object.entries(server.env ?? {})
                ) as any,
              ),
            }
          : {
              type: "remote" as const,
              url: server.url,
              headers: Object.fromEntries(
                (Array.isArray(server.headers)
                  ? server.headers.map((entry: any) => [entry.name, entry.value])
                  : Object.entries(server.headers ?? {})
                ) as any,
              ),
            }
        return [{ name, config }]
      })
    if (registered.length === 0) return
    const effect = Effect.gen(function* () {
      const mcp = yield* McpService
      const tools = yield* ToolService
      if (full) {
        for (const server of registered) {
          yield* mcp.add(server.name, server.config as any).pipe(Effect.catch(() => Effect.void))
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
          editor.add(makeMcpTool(mcp, { codemode, allow, servers: registered }))
        })
        log.debug("mcp gateway installed", { tools: discovered.length, servers: registered.map((item) => item.name) })
      } else {
        yield* tools.transform((editor: any) => {
          for (const tool of editor.list()) {
            if (tool.name === "mcp") editor.remove(tool.id)
          }
          editor.add(makeMcpTool(mcp, { codemode, allow, servers: registered }))
        })
        log.debug("mcp gateway installed", {
          tools: 0,
          servers: registered.map((item) => item.name),
          lazy: true,
        })
      }
    })
    await this.runtime.runPromise(Effect.provideService(Scope.Scope, this.scope)(this.instances.provide(session)(effect)) as any)
    this.log.info("mcp servers registered", { sessionID: session.id, count: configured.size })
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

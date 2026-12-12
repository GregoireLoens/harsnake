import { agent, methods, ndJsonStream, RequestError } from "@agentclientprotocol/sdk"
import { Effect } from "effect"
import { Readable, Writable } from "node:stream"
import { existsSync } from "node:fs"
import { fileURLToPath } from "node:url"
import type { CoreHost } from "../host.js"
import type { Logger } from "../logger.js"

type SessionState = {
  id: string
  cwd: string
  info: any
  mcpServers: any[]
  additionalDirectories: string[]
  capabilities: any
  active?: { cancelled: boolean; failed?: any }
  unsubscribe?: () => Promise<void>
  toolNames: Map<string, string>
  toolInputs: Map<string, any>
  lastUsage?: any
  lastCost?: number
}

function iso(value: any): string | undefined {
  if (value === undefined || value === null) return undefined
  if (typeof value === "string") {
    const time = Date.parse(value)
    return Number.isNaN(time) ? value : new Date(time).toISOString()
  }
  if (typeof value === "number") return new Date(value).toISOString()
  if (typeof value === "object" && typeof value.epochMillis === "number") return new Date(value.epochMillis).toISOString()
  return undefined
}

function toolKind(name: string): any {
  if (["read", "glob", "grep", "search", "list"].includes(name)) return "search"
  if (["edit", "write", "patch"].includes(name)) return "edit"
  if (["shell", "execute"].includes(name)) return "execute"
  if (["webfetch", "websearch"].includes(name)) return "fetch"
  if (["task", "subagent"].includes(name)) return "other"
  return "other"
}

function textContent(text: string): any {
  return { type: "text", text }
}

function promptText(params: any): { text: string; files: any[] } {
  const parts: string[] = []
  const files: any[] = []
  const attach = (uri: string, name: string | undefined, mime: string | undefined) => {
    if (uri.startsWith("data:")) {
      files.push({ uri, source: { type: "inline" }, name: name ?? mime ?? "attachment" })
      return true
    }
    if (!uri.startsWith("file://")) return false
    try {
      const path = fileURLToPath(uri)
      if (!existsSync(path)) return false
      files.push({ uri, source: { type: "uri", uri }, name: name ?? path.split("/").pop() ?? "file" })
      return true
    } catch {
      return false
    }
  }
  for (const block of params.prompt ?? []) {
    if (block.type === "text") parts.push(block.text)
    else if (block.type === "resource_link") {
      if (!attach(block.uri, block.name, block.mimeType)) parts.push(`[file: ${block.uri}]`)
    } else if (block.type === "resource" && block.resource?.text) parts.push(block.resource.text)
    else if (block.type === "image") {
      if (block.data) {
        attach(`data:${block.mimeType ?? "image/png"};base64,${block.data}`, "image", block.mimeType)
      } else if (block.uri) {
        attach(block.uri, "image", block.mimeType)
      }
    }
  }
  return { text: parts.join("\n"), files }
}

export class AcpServer {
  private readonly sessions = new Map<string, SessionState>()
  private clientCapabilities: any = {}

  constructor(
    private readonly host: CoreHost,
    private readonly log: Logger,
  ) {}

  async run(): Promise<void> {
    const app = agent({ name: "harsnake" })
    this.register(app)
    const stream = ndJsonStream(Writable.toWeb(process.stdout) as any, Readable.toWeb(process.stdin) as any)
    const connection = app.connect(stream)
    this.log.info("acp connected")
    await connection.closed
    this.log.info("acp closed")
  }

  private register(app: any): void {
    app.onRequest(methods.agent.initialize, async (ctx: any) => {
      this.clientCapabilities = ctx.params?.clientCapabilities ?? {}
      this.log.info("acp initialize", { client: ctx.params?.clientInfo })
      return {
        protocolVersion: 1,
        agentCapabilities: {
          loadSession: true,
          mcpCapabilities: { http: true, sse: false },
          promptCapabilities: { embeddedContext: true, image: true },
          sessionCapabilities: {
            list: {},
            delete: {},
            additionalDirectories: {},
            resume: {},
            close: {},
          },
        },
        authMethods: [],
        agentInfo: { name: "harsnake", version: "0.1.0" },
      }
    })

    app.onRequest(methods.agent.authenticate, async () => {
      throw RequestError.methodNotFound("authenticate")
    })

    app.onRequest(methods.agent.session.new, async (ctx: any) => {
      const cwd = ctx.params.cwd
      if (typeof cwd !== "string" || !cwd.startsWith("/")) {
        throw RequestError.invalidParams({ cwd }, "cwd must be an absolute path")
      }
      const info = await this.host.createSession({ cwd, title: "New session" })
      await this.host.installShell(info, ctx.client, this.clientCapabilities?.terminal === true).catch((error) => {
        this.log.warn("shell tool installation failed", { error: String(error) })
      })
      await this.host.installMcp(info, ctx.params.mcpServers ?? []).catch((error) => {
        this.log.warn("mcp installation failed", { error: String(error) })
      })
      const state: SessionState = {
        id: info.id,
        cwd,
        info,
        mcpServers: ctx.params.mcpServers ?? [],
        additionalDirectories: ctx.params.additionalDirectories ?? [],
        capabilities: ctx.params,
        toolNames: new Map(),
        toolInputs: new Map(),
      }
      this.sessions.set(info.id, state)
      this.log.info("acp session new", { sessionID: info.id, cwd })
      return {
        sessionId: info.id,
        modes: {
          currentModeId: info.agent ?? "build",
          availableModes: [
            { id: "build", name: "Build", description: "Default coding agent" },
            { id: "plan", name: "Plan", description: "Plan before editing" },
            { id: "explore", name: "Explore", description: "Read-only exploration" },
          ],
        },
        configOptions: [],
      }
    })

    app.onRequest(methods.agent.session.load, async (ctx: any) => {
      const state = await this.attach(ctx.params.sessionId, ctx.params.cwd, ctx.params)
      await this.host.installShell(state.info, ctx.client, this.clientCapabilities?.terminal === true).catch((error) => {
        this.log.warn("shell tool installation failed", { error: String(error) })
      })
      await this.host.installMcp(state.info, ctx.params.mcpServers ?? []).catch((error) => {
        this.log.warn("mcp installation failed", { error: String(error) })
      })
      await this.replay(ctx, state)
      return {}
    })

    app.onRequest(methods.agent.session.resume, async (ctx: any) => {
      const state = await this.attach(ctx.params.sessionId, ctx.params.cwd, ctx.params)
      await this.host.installShell(state.info, ctx.client, this.clientCapabilities?.terminal === true).catch((error) => {
        this.log.warn("shell tool installation failed", { error: String(error) })
      })
      await this.host.installMcp(state.info, ctx.params.mcpServers ?? []).catch((error) => {
        this.log.warn("mcp installation failed", { error: String(error) })
      })
      return { sessionId: state.id }
    })

    app.onRequest(methods.agent.session.list, async (ctx: any) => {
      const result = await this.host.list({
        directory: ctx.params.cwd,
        limit: ctx.params.limit,
      })
      return {
        sessions: result.data.map((info: any) => ({
          sessionId: info.id,
          cwd: info.location?.directory ?? ctx.params.cwd,
          title: info.title,
          updatedAt: iso(info.time?.updated ?? info.time?.created),
        })),
        nextCursor: result.cursor?.next?.id ?? undefined,
      }
    })

    app.onRequest(methods.agent.session.delete, async (ctx: any) => {
      await this.host.remove(ctx.params.sessionId)
      const state = this.sessions.get(ctx.params.sessionId)
      if (state?.unsubscribe) await state.unsubscribe()
      this.sessions.delete(ctx.params.sessionId)
      return {}
    })

    // ACP v1 has no stable fork method; Harsnake exposes the spec's session/fork
    // extension over the same ACP channel.
    app.onRequest("session/fork", (params: any) => params ?? {}, async (ctx: any) => {
      if (typeof ctx.params?.sessionId !== "string") {
        throw RequestError.invalidParams(ctx.params, "sessionId is required")
      }
      const info = await this.host.fork(ctx.params.sessionId, ctx.params.messageID ?? ctx.params.before)
      const cwd = info.location?.directory ?? ctx.params.cwd
      await this.host.installShell(info, ctx.client, this.clientCapabilities?.terminal === true).catch((error) => {
        this.log.warn("shell tool installation failed", { error: String(error) })
      })
      await this.host.installMcp(info, ctx.params.mcpServers ?? []).catch((error) => {
        this.log.warn("mcp installation failed", { error: String(error) })
      })
      const state: SessionState = {
        id: info.id,
        cwd,
        info,
        mcpServers: ctx.params.mcpServers ?? [],
        additionalDirectories: ctx.params.additionalDirectories ?? [],
        capabilities: ctx.params,
        toolNames: new Map(),
        toolInputs: new Map(),
      }
      this.sessions.set(info.id, state)
      this.log.info("acp session fork", { sessionID: info.id, parent: ctx.params.sessionId })
      return {
        sessionId: info.id,
        modes: {
          currentModeId: info.agent ?? "build",
          availableModes: [
            { id: "build", name: "Build", description: "Default coding agent" },
            { id: "plan", name: "Plan", description: "Plan before editing" },
            { id: "explore", name: "Explore", description: "Read-only exploration" },
          ],
        },
      }
    })

    app.onRequest(methods.agent.session.close, async (ctx: any) => {
      const state = this.sessions.get(ctx.params.sessionId)
      if (state?.unsubscribe) await state.unsubscribe()
      this.sessions.delete(ctx.params.sessionId)
      return {}
    })

    app.onRequest(methods.agent.session.setMode, async (ctx: any) => {
      const state = this.require(ctx.params.sessionId)
      await this.host.switchAgent(state.id, ctx.params.modeId)
      await ctx.client.notify(methods.client.session.update, {
        sessionId: state.id,
        update: { sessionUpdate: "current_mode_update", currentModeId: ctx.params.modeId },
      })
      return {}
    })

    app.onRequest(methods.agent.session.setConfigOption, async (ctx: any) => {
      const state = this.require(ctx.params.sessionId)
      if (ctx.params.configId === "model") {
        const [providerID, rest] = String(ctx.params.value).split("/")
        const [id, variant] = rest.split("#")
        if (!providerID || !id) throw RequestError.invalidParams({ value: ctx.params.value }, "invalid model")
        await this.host.switchModel(state.id, { providerID, id, variant })
        await ctx.client.notify(methods.client.session.update, {
          sessionId: state.id,
          update: { sessionUpdate: "config_option_update", configId: "model", value: ctx.params.value },
        })
        return {}
      }
      throw RequestError.invalidParams({ configId: ctx.params.configId }, "unknown config option")
    })

    app.onRequest(methods.agent.session.prompt, async (ctx: any) => {
      const state = this.require(ctx.params.sessionId)
      if (state.active) throw new RequestError(-32002, "Session is busy")
      const active: { cancelled: boolean; failed?: any } = { cancelled: false }
      state.active = active
      state.lastUsage = undefined
      state.lastCost = undefined
      const { text, files } = promptText(ctx.params)
      state.unsubscribe = this.host.subscribe((event) => {
        void this.translate(ctx, state, event).catch((error) => {
          this.log.warn("acp event translation failed", { error: String(error) })
        })
        return Effect.void
      })
      try {
        await this.host.prompt(state.id, text, files)
        if (state.info?.title === "New session") {
          const title = text.split("\n")[0].trim().slice(0, 60) || "New session"
          if (title !== "New session") {
            await this.host.rename(state.id, title).catch(() => {})
            state.info.title = title
            await this.notify(ctx, state, { sessionUpdate: "session_info_update", title })
          }
        }
        await this.host.wait(state.id)
      } catch (error) {
        active.failed = error
        this.log.error("prompt failed", { sessionID: state.id, error: String(error) })
      } finally {
        if (state.unsubscribe) await state.unsubscribe()
        state.unsubscribe = undefined
        state.active = undefined
      }
      if (active.cancelled) {
        return { stopReason: "cancelled" }
      }
      if (active.failed) {
        return {
          stopReason: "refusal",
          _meta: { error: String(active.failed), "harsnake/usage": state.lastUsage },
        }
      }
      return {
        stopReason: "end_turn",
        _meta: state.lastUsage
          ? {
              "harsnake/usage": {
                input: state.lastUsage.input,
                output: state.lastUsage.output,
                reasoning: state.lastUsage.reasoning,
                cacheRead: state.lastUsage.cache?.read,
                cacheWrite: state.lastUsage.cache?.write,
                cost: state.lastCost,
              },
            }
          : undefined,
      }
    })

    app.onNotification(methods.agent.session.cancel, async (ctx: any) => {
      const state = this.sessions.get(ctx.params.sessionId)
      if (!state) return
      if (state.active) state.active.cancelled = true
      await this.host.interrupt(state.id)
    })
  }

  private require(sessionID: string): SessionState {
    const state = this.sessions.get(sessionID)
    if (!state) throw new RequestError(-32001, `Unknown session ${sessionID}`)
    return state
  }

  private async attach(sessionID: string, cwd: string, params: any): Promise<SessionState> {
    const info = await this.host.get(sessionID)
    if (!info) throw new RequestError(-32001, `Unknown session ${sessionID}`)
    if (info.location?.directory !== cwd) {
      throw RequestError.invalidParams({ cwd }, "cwd does not match the session")
    }
    const state: SessionState = {
      id: sessionID,
      cwd,
      info,
      mcpServers: params.mcpServers ?? [],
      additionalDirectories: params.additionalDirectories ?? [],
      capabilities: params,
      toolNames: new Map(),
      toolInputs: new Map(),
    }
    this.sessions.set(sessionID, state)
    return state
  }

  private async translate(ctx: any, state: SessionState, event: any): Promise<void> {
    if (event.type === "permission.asked") {
      if (event.data.sessionID !== state.id) return
      await this.askPermission(ctx, state, event)
      return
    }
    if (event.data?.sessionID && event.data.sessionID !== state.id) return

    switch (event.type) {
      case "session.text.delta":
        await this.notify(ctx, state, {
          sessionUpdate: "agent_message_chunk",
          messageId: event.data.assistantMessageID,
          content: textContent(event.data.delta),
        })
        return
      case "session.reasoning.delta":
        await this.notify(ctx, state, {
          sessionUpdate: "agent_thought_chunk",
          messageId: event.data.assistantMessageID,
          content: textContent(event.data.delta),
        })
        return
      case "session.tool.input.started":
        state.toolNames.set(event.data.id, event.data.name)
        await this.notify(ctx, state, {
          sessionUpdate: "tool_call",
          toolCallId: event.data.id,
          title: event.data.name,
          name: event.data.name,
          kind: toolKind(event.data.name),
          status: "pending",
        })
        return
      case "session.tool.input.ended": {
        let input: unknown = event.data.text
        try {
          input = JSON.parse(event.data.text)
        } catch {}
        state.toolInputs.set(event.data.id, input)
        await this.notify(ctx, state, {
          sessionUpdate: "tool_call_update",
          toolCallId: event.data.id,
          rawInput: input,
          status: "in_progress",
        })
        return
      }
      case "session.tool.called":
        await this.notify(ctx, state, {
          sessionUpdate: "tool_call_update",
          toolCallId: event.data.id,
          rawInput: event.data.input,
          status: "in_progress",
        })
        return
      case "session.tool.success":
        await this.notify(ctx, state, {
          sessionUpdate: "tool_call_update",
          toolCallId: event.data.id,
          status: "completed",
          rawOutput: event.data.content,
          content: this.toolContent(event.data.content),
        })
        return
      case "session.tool.failed":
        await this.notify(ctx, state, {
          sessionUpdate: "tool_call_update",
          toolCallId: event.data.id,
          status: "failed",
          rawOutput: event.data.error,
        })
        return
      case "session.step.ended": {
        state.lastUsage = event.data.tokens
        state.lastCost = event.data.cost
        this.log.debug("token.ledger", {
          sessionID: state.id,
          input: event.data.tokens?.input,
          output: event.data.tokens?.output,
          reasoning: event.data.tokens?.reasoning,
          cacheRead: event.data.tokens?.cache?.read,
          cacheWrite: event.data.tokens?.cache?.write,
          cost: event.data.cost,
        })
        return
      }
      case "session.execution.failed":
        state.active && (state.active.failed = event.data)
        return
      case "session.execution.interrupted":
        state.active && (state.active.cancelled = true)
        return
      case "session.updated": {
        await this.notify(ctx, state, {
          sessionUpdate: "session_info_update",
          title: event.data.title,
        })
        return
      }
    }
  }

  private toolContent(content: any[]): any[] {
    return (content ?? []).map((item) => {
      if (item.type === "text") {
        return { type: "content", content: { type: "text", text: item.text } }
      }
      if (item.type === "file") {
        return {
          type: "content",
          content: { type: "resource_link", uri: item.uri, mimeType: item.mime, name: item.name },
        }
      }
      return { type: "content", content: { type: "text", text: JSON.stringify(item) } }
    })
  }

  private async notify(ctx: any, state: SessionState, update: any): Promise<void> {
    await ctx.client.notify(methods.client.session.update, { sessionId: state.id, update })
  }

  private async askPermission(ctx: any, state: SessionState, event: any): Promise<void> {
    const data = event.data
    const toolCallId = data.source?.id ?? data.id
    const title = `${data.action}: ${(data.resources ?? []).join(", ")}`
    try {
      const response = await ctx.client.request(methods.client.session.requestPermission, {
        sessionId: state.id,
        toolCall: {
          toolCallId,
          title,
          kind: toolKind(data.action),
          status: "pending",
          rawInput: { resources: data.resources, save: data.save, metadata: data.metadata },
        },
        options: [
          { optionId: "once", name: "Allow once", kind: "allow_once" },
          { optionId: "always", name: "Allow always", kind: "allow_always" },
          { optionId: "reject", name: "Reject", kind: "reject_once" },
        ],
      })
      let reply: "once" | "always" | "reject" = "reject"
      if (response.outcome?.outcome === "selected") {
        const optionId = response.outcome.optionId
        reply = optionId === "always" ? "always" : optionId === "once" ? "once" : "reject"
      }
      await this.host.permissionReply(
        state.info,
        data.id,
        reply,
        reply === "reject" ? "The user declined this tool call" : undefined,
      )
    } catch (error) {
      this.log.warn("permission failed", { sessionID: state.id, error: String(error) })
      await this.host
        .permissionReply(state.info, data.id, "reject", "The user declined this tool call")
        .catch(() => {})
    }
  }

  private async replay(ctx: any, state: SessionState): Promise<void> {
    const messages = await this.host.messages(state.id)
    const limit = Math.max(0, messages.length - 100)
    for (const message of messages.slice(limit)) {
      if (message.type === "user" && typeof message.text === "string") {
        await this.notify(ctx, state, {
          sessionUpdate: "user_message_chunk",
          messageId: message.id,
          content: textContent(message.text),
        })
      }
      if (message.type === "assistant" && Array.isArray(message.content)) {
        for (const part of message.content) {
          if (part.type === "text") {
            await this.notify(ctx, state, {
              sessionUpdate: "agent_message_chunk",
              messageId: message.id,
              content: textContent(part.text),
            })
          }
        }
      }
    }
  }
}

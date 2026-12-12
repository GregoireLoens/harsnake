import { Effect, Schema } from "effect"
import { Error as ToolError } from "@opencode/schema/tool"
import { Permission } from "@opencode/core/permission"

const Input = Schema.Struct({
  action: Schema.Literals(["list", "describe", "call"]).annotate({
    description: "list servers and tools, describe one tool schema, or call one tool",
  }),
  server: Schema.optional(Schema.String).annotate({ description: "MCP server name" }),
  tool: Schema.optional(Schema.String).annotate({ description: "MCP tool name" }),
  input: Schema.optional(Schema.Record(Schema.String, Schema.Unknown)).annotate({
    description: "Arguments for action=call",
  }),
})

function text(value: unknown): string {
  if (typeof value === "string") return value
  return JSON.stringify(value, null, 2)
}

function match(pattern: string, server: string, tool?: string): boolean {
  if (pattern === "*" || pattern === server) return true
  if (pattern === `${server}.*`) return true
  if (pattern.startsWith(`${server}.`) || pattern.startsWith(`${server}/`)) {
    if (tool === undefined) return true
    return pattern === `${server}.${tool}` || pattern === `${server}/${tool}`
  }
  return false
}

export function makeMcpTool(
  mcp: any,
  options: { codemode?: boolean; allow?: string[]; servers?: Array<{ name: string; config: any }> } = {},
) {
  const allow = options.allow ?? []
  const localServers = options.servers ?? []
  const allowed = (server: string, tool?: string) =>
    allow.length === 0 || allow.some((pattern) => match(pattern, server, tool))
  return {
    name: "mcp",
    description:
      "Access MCP servers lazily. Use action=list to see servers and tool names, action=describe to load a tool schema, and action=call to run it. Never guess tool names or schemas.",
    input: Input,
    options: { permission: "mcp", codemode: options.codemode === true },
    execute: (input: any, context: any) =>
      Effect.gen(function* () {
        if (input.server && !allowed(input.server, input.tool)) {
          throw new ToolError({ message: `MCP tool is not allowed: ${input.server}${input.tool ? `/${input.tool}` : ""}` })
        }
        const permission = yield* Permission.Service
        const resource = input.server ? (input.tool ? `${input.server}/${input.tool}` : input.server) : "*"
        yield* permission
          .assert({
            action: "mcp",
            resources: [resource],
            save: ["*"],
            metadata: { action: input.action },
            ...Permission.invocation(context),
          })
          .pipe(
            Effect.catch((error: any) =>
              Effect.fail(new ToolError({ message: String(error?.message ?? error) })),
            ),
          )

        const ensure = (name: string) =>
          Effect.gen(function* () {
            const local = localServers.find((server) => server.name === name)
            if (localServers.length > 0 && !local) {
              return yield* Effect.fail(new ToolError({ message: `MCP server not found: ${name}` }))
            }
            if (local) yield* mcp.add(name, local.config).pipe(Effect.catch(() => Effect.void))
            yield* mcp.connect(name).pipe(Effect.catch(() => Effect.void))
          })
        if (input.action === "list") {
          const known = localServers.length > 0 ? localServers.map((server) => ({ name: server.name })) : yield* mcp.servers()
          const names = known.map((server: any) => server.name).filter((name: string) => allowed(name))
          yield* Effect.forEach(names, (name: string) => ensure(name), {
            concurrency: "unbounded",
            discard: true,
          })
          yield* mcp.awaitStartup().pipe(Effect.catch(() => Effect.void))
          const [servers, tools]: any = yield* Effect.all([mcp.servers(), mcp.tools()], { concurrency: "unbounded" })
          const visible = servers.filter((server: any) => allowed(server.name))
          const visibleTools = tools.filter((tool: any) => allowed(tool.server, tool.name))
          return {
            content: [
              {
                type: "text" as const,
                text: text({
                  servers: visible.map((server: any) => ({
                    name: server.name,
                    status: server.status,
                    tools: visibleTools.filter((tool: any) => tool.server === server.name).length,
                  })),
                  tools: visibleTools.map((tool: any) => ({
                    server: tool.server,
                    name: tool.name,
                    description: tool.description ?? "",
                  })),
                }),
              },
            ],
          }
        }

        if (input.action === "describe") {
          if (!input.server || !input.tool) throw new ToolError({ message: "describe requires server and tool" })
          yield* ensure(input.server)
          yield* mcp.awaitStartup().pipe(Effect.catch(() => Effect.void))
          const found = (yield* mcp.tools()).find(
            (tool: any) => tool.server === input.server && tool.name === input.tool,
          )
          if (!found) throw new ToolError({ message: `MCP tool not found: ${input.server}/${input.tool}` })
          return {
            content: [
              {
                type: "text" as const,
                text: text({
                  server: found.server,
                  name: found.name,
                  description: found.description ?? "",
                  inputSchema: found.inputSchema,
                  outputSchema: found.outputSchema,
                }),
              },
            ],
          }
        }

        if (!input.server || !input.tool) throw new ToolError({ message: "call requires server and tool" })
        yield* ensure(input.server)
        yield* mcp.awaitStartup().pipe(Effect.catch(() => Effect.void))
        const result = yield* mcp.callTool({
          server: input.server,
          name: input.tool,
          args: input.input ?? {},
          sessionID: context.sessionID,
        })
        const content = (result.content ?? []).map((item: any) => {
          if (item.type === "text") return { type: "text" as const, text: item.text }
          return { type: "text" as const, text: text(item) }
        })
        return {
          content: content.length > 0 ? content : [{ type: "text" as const, text: text(result) }],
          metadata: { server: input.server, tool: input.tool },
        }
      }).pipe(
        Effect.catch((error: any) =>
          Effect.fail(
            error instanceof ToolError
              ? error
              : new ToolError({ message: String(error?.message ?? error) }),
          ),
        ),
      ),
  }
}

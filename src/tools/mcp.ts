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

export function makeMcpTool(mcp: any, options: { codemode?: boolean } = {}) {
  return {
    name: "mcp",
    description:
      "Access MCP servers lazily. Use action=list to see servers and tool names, action=describe to load a tool schema, and action=call to run it. Never guess tool names or schemas.",
    input: Input,
    options: { permission: "mcp", codemode: options.codemode === true },
    execute: (input: any, context: any) =>
      Effect.gen(function* () {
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

        if (input.action === "list") {
          const [servers, tools]: any = yield* Effect.all([mcp.servers(), mcp.tools()], { concurrency: "unbounded" })
          return {
            content: [
              {
                type: "text" as const,
                text: text({
                  servers: servers.map((server: any) => ({
                    name: server.name,
                    status: server.status,
                    tools: tools.filter((tool: any) => tool.server === server.name).length,
                  })),
                  tools: tools.map((tool: any) => ({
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

import { Effect } from "effect"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { AbsolutePath } from "@opencode/schema/schema"
import { Artifact } from "@opencode/core/artifact"
import { Generate } from "@opencode/core/generate"
import { Voice } from "@opencode/core/voice"
import { UsageLimits } from "@opencode/core/usage-limits"
import { WebSearch } from "@opencode/core/websearch"
import { Reference } from "@opencode/core/reference"
import { Form } from "@opencode/core/form"
import { Rpc } from "@opencode/core/rpc"
import { WorktreeStrategies } from "@opencode/core/worktree/strategies"
import { McpTool } from "@opencode/core/tool/mcp"

const directory = AbsolutePath.make(process.cwd())

/**
 * Replacements applied to every Location graph in the `core.profile = "lean"` profile.
 *
 * These nodes are optional for an ACP-first harness: Harsnake has no artifact store,
 * media generation, voice, web search, form UI, RPC server, worktree strategy picker,
 * or direct MCP tool registry. Mocking the nodes keeps their tiny service surface for
 * plugins and callers while skipping the real layer and its dependency graph.
 */
export const leanReplacements: LayerNode.Replacements = [
  Artifact.node.mock({
    enabled: () => Effect.succeed(false),
    providers: () => Effect.succeed([]),
    prompts: () => Effect.succeed({} as any),
    list: () => Effect.succeed([]),
  } as any),
  Generate.node.mock({} as any),
  Voice.node.mock({} as any),
  UsageLimits.node.mock({ get: () => Effect.succeed(undefined) }),
  WebSearch.node.mock({
    available: () => Effect.succeed(false),
    providers: () => Effect.succeed([]),
    default: () => Effect.succeed(undefined),
    select: () => Effect.void,
  } as any),
  Reference.node.mock({ list: () => Effect.succeed([]) }),
  Form.node.mock({ close: Effect.void, list: () => Effect.succeed([]) } as any),
  Rpc.node.mock({ close: Effect.void } as any),
  WorktreeStrategies.node.mock({
    directory,
    get: () => ({ directory, strategies: new Map(), selected: "" }),
  } as any),
  McpTool.node.mock({ flush: Effect.void } as any),
]

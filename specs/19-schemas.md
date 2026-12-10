# 19 — Schémas canoniques

> Types de référence pour l'implémentation. Les noms sont stables ; les détails peuvent évoluer avec le Core.

## 1. Identifiants

```ts
type SessionID = string        // "ses_" + ULID descendant
type MessageID = string        // "msg_" + ULID
type PartID = string           // "prt_" + ULID
type EventID = string          // "evt_" + ULID
type CallID = string           // fourni par le provider
type ToolOutputID = string     // "out_" + ULID
type TurnID = string           // "turn_" + ULID
type StepID = string           // "step_" + ULID
type AgentID = string          // "build", "explore", ...
type ModelRef = string         // "provider/model" ou "provider/model#variant"
```

Règles :

- les IDs sont opaques pour le client ;
- un ID n'est jamais réutilisé ;
- un ID de session est stable après fork/load ;
- un ID de tool call est unique par message.

## 2. Session

```ts
interface SessionInfo {
  id: SessionID
  slug: string
  version: string
  projectID: string
  parentID?: SessionID
  forkSessionID?: SessionID
  forkBoundary?: { messageID: MessageID; part?: number }
  location: { directory: string; workspaceID?: string }
  subpath?: string
  title: string
  agent?: AgentID
  model?: ModelRef
  metadata: Record<string, unknown>
  permissions: PermissionRule[]
  time: {
    created: number
    updated: number
    archived?: number
    idle?: number
    viewed?: number
  }
  revert?: Revert
  usage: Usage
  outcome?: "succeeded" | "failed" | "cancelled"
}
```

## 3. Message

```ts
type MessageType =
  | "user" | "assistant" | "system" | "synthetic"
  | "skill" | "shell" | "compaction" | "idle"

interface MessageInfo {
  id: MessageID
  sessionID: SessionID
  type: MessageType
  seq: number
  time: { created: number; updated: number }
  data: MessageData
}
```

### 3.1 User

```ts
interface UserData {
  text: string
  files?: FileRef[]
  agents?: AgentID[]
  skills?: string[]
  metadata?: Record<string, unknown>
}
```

### 3.2 Assistant

```ts
interface AssistantData {
  model: ModelRef
  agent: AgentID
  content: AssistantPart[]
  finish?: "stop" | "length" | "tool_calls" | "content_filter" | "error"
  usage?: Usage
  error?: SessionError
  retry?: { attempt: number; nextAt: number; error: SessionError }
}
```

### 3.3 Synthetic

```ts
interface SyntheticData {
  text: string
  source: "shell" | "subagent" | "system" | "compaction"
  metadata?: Record<string, unknown>
}
```

### 3.4 Shell

```ts
interface ShellData {
  command: string
  output?: string
  exitCode?: number
  durationMs?: number
  background?: boolean
}
```

### 3.5 Compaction

```ts
interface CompactionData {
  status: "running" | "completed" | "failed"
  summary?: string
  error?: string
  range?: { from: MessageID; to: MessageID }
}
```

## 4. Parties

```ts
type PartType =
  | "text" | "reasoning" | "tool" | "file" | "patch" | "compaction"

interface PartInfo {
  messageID: MessageID
  sessionID: SessionID
  ordinal: number
  type: PartType
  callID?: CallID
  data: PartData
}
```

### 4.1 Texte

```ts
{ type: "text"; text: string }
```

### 4.2 Raisonnement

```ts
{ type: "reasoning"; text: string; signature?: string }
```

### 4.3 Outil

```ts
{
  type: "tool"
  callID: CallID
  name: string
  input: unknown
  status: "pending" | "running" | "completed" | "error" | "interrupted"
  output?: ToolOutput
  error?: ToolError
  metadata?: Record<string, unknown>
}
```

### 4.4 Fichier

```ts
{ type: "file"; path: string; mime: string; size?: number; hash?: string }
```

### 4.5 Patch

```ts
{ type: "patch"; path: string; diff: string; additions: number; deletions: number }
```

## 5. Inbox

```ts
interface InboxInfo {
  id: MessageID
  sessionID: SessionID
  type: "user" | "synthetic" | "compaction" | "move"
  payload: UserData | SyntheticData | CompactionData | MoveData
  delivery: "steer" | "queue"
  wakeOnRestart: boolean
  enqueuedSeq: number
  timeCreated: number
}
```

## 6. Outils

```ts
interface ToolDefinition {
  name: string
  description: string
  input: JsonSchema
  output?: JsonSchema
  freeform?: { field: string }
  idempotent?: boolean
  durable?: boolean
}

interface ToolCall {
  callID: CallID
  name: string
  input: unknown
}

interface ToolResult {
  content: ToolContent[]
  metadata?: Record<string, unknown>
  output?: unknown
}

type ToolContent =
  | { type: "text"; text: string }
  | { type: "file"; path: string; mime: string }
  | { type: "image"; path: string; mime: string }
```

## 7. Permissions

```ts
type PermissionEffect = "allow" | "deny" | "ask"

interface PermissionRule {
  action: string
  resource: string
  effect: PermissionEffect
}

interface PermissionRequest {
  id: string
  sessionID: SessionID
  action: string
  resources: string[]
  save?: string[]
  metadata?: Record<string, unknown>
  source?: { type: "tool"; messageID: MessageID; callID: CallID }
  message?: string
}

type PermissionReply = "once" | "always" | "reject"
```

## 8. Providers

```ts
interface ProviderProfile {
  id: string
  type: "openai-compatible"
  baseURL: string
  apiKey?: string
  headers?: Record<string, string>
  timeoutMs?: number
  models: Record<string, ModelProfile>
}

interface ModelProfile {
  id: string
  context: number
  output: number
  tokenizer: "qwen" | "llama" | "deepseek" | "glm" | "openai" | "approx"
  toolFormat: "openai" | "json" | "xml"
  reasoning: "none" | "field" | "inline" | "separate"
  supportsTools: boolean
  supportsImages: boolean
  supportsParallelTools: boolean
  temperature?: number
  topP?: number
  maxOutput?: number
  compatibility?: Record<string, unknown>
}
```

## 9. Usage

```ts
interface Usage {
  input: number
  output: number
  reasoning?: number
  cacheRead?: number
  cacheWrite?: number
  total: number
  cost?: number
  currency?: "USD"
}
```

## 10. Token ledger

```ts
interface TokenLedger {
  model: string
  estimated: boolean
  sections: {
    system: number
    tools: number
    instructions: number
    skills: number
    mcp: number
    summary: number
    history: number
    toolOutputs: number
    user: number
  }
  input: number
  output: number
  cacheRead: number
  cacheWrite: number
  total: number
  budget: number
}
```

## 11. Erreurs

```ts
interface HarsnakeError {
  code: string
  message: string
  retryable: boolean
  details?: Record<string, unknown>
  cause?: unknown
}
```

## 12. ACP

```ts
interface AcpSessionAttachment {
  sessionID: SessionID
  cwd: string
  additionalDirectories: string[]
  mcpServers: McpServer[]
  clientCapabilities: ClientCapabilities
}
```

## 13. Événements

```ts
interface DurableEvent<T = unknown> {
  id: EventID
  type: string
  created: number
  location?: { directory: string; workspaceID?: string }
  durable: { aggregateID: SessionID; seq: number; version: number }
  data: T
}

interface EphemeralEvent<T = unknown> {
  id: EventID
  type: string
  created: number
  location?: { directory: string; workspaceID?: string }
  data: T
}
```

## 14. Règles de compatibilité

- Un champ ajouté est optionnel.
- Un champ renommé casse la compatibilité.
- Un événement durable porte une version.
- Un événement rejoué avec un payload différent est une erreur.
- Un client ACP inconnu ignore `_meta`.
- Un provider inconnu est une erreur config.

## 15. Critères d'acceptation

1. Tous les types sont exportés.
2. Les schémas sont validés à la frontière.
3. Les IDs sont brandés.
4. Les événements durables sont versionnés.
5. Les messages ont un `seq` unique.
6. Les parties ont un `ordinal` unique.
7. Les permissions sont ordonnées.
8. Les tool results sont bornés.
9. Le ledger est sérialisable.
10. Aucun type ne dépend d'un package UI.

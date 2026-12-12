# 03 — Protocole ACP

## 1. Transport

- **stdio** : stdin/stdout du process.
- **NDJSON** : un objet JSON par ligne, UTF-8, terminé par `\n`.
- **JSON-RPC 2.0** : requêtes, réponses, notifications.
- Taille maximale d'un message : **8 Mio** (configurable, mais jamais > 32 Mio).
- Un message trop gros est une erreur de transport, pas un crash.
- stdout est réservé au protocole. Toute autre écriture est un bug.

### 1.1 Exemple

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{...}}
{"jsonrpc":"2.0","id":1,"result":{...}}
{"jsonrpc":"2.0","method":"session/update","params":{...}}
```

### 1.2 Ordre

- Les réponses peuvent arriver dans un ordre différent des requêtes.
- Les notifications d'une même session DOIVENT être ordonnées.
- Les notifications de sessions différentes PEUVENT être entrelacées.

## 2. Capacités de l'agent

`initialize` retourne :

```json
{
  "protocolVersion": 1,
  "agentCapabilities": {
    "loadSession": true,
    "mcpCapabilities": { "http": true, "sse": false },
    "promptCapabilities": { "embeddedContext": true, "image": true },
    "sessionCapabilities": {
      "additionalDirectories": {},
      "close": {},
      "delete": {},
      "fork": {},
      "list": {},
      "resume": {}
    }
  },
  "agentInfo": { "name": "Harsnake", "version": "0.1.0" },
  "authMethods": []
}
```

### 2.1 Pas d'authentification

- Harsnake ne gère pas l'auth : le client lance le process avec les droits de l'utilisateur.
- `authMethods` est vide.
- `authenticate` retourne `MethodNotFound` ou une erreur explicite.
- Les clés API viennent de l'environnement ou de la config locale.

### 2.2 Extensions

Les extensions sont déclarées dans `_meta` et préfixées :

- `harsnake/steering` : support du steering ;
- `harsnake/compaction` : progression de compaction ;
- `harsnake/usage` : usage détaillé ;
- `harsnake/child-session-updates` : mises à jour des sous-agents ;
- `harsnake/retry` : retry planifié.

Un client qui ne comprend pas `_meta` doit ignorer le champ.

## 3. Méthodes

### 3.1 `initialize`

**Requête** :

```ts
{
  protocolVersion: number
  clientCapabilities?: {
    fs?: { readTextFile?: boolean; writeTextFile?: boolean }
    terminal?: boolean
    elicitation?: { form?: object }
    session?: { compaction?: object }
    _meta?: Record<string, unknown>
  }
  clientInfo?: { name: string; version: string }
}
```

**Réponse** : capacités ci-dessus.

**Règles** :

- `protocolVersion` non supporté → erreur `InvalidRequest`.
- Les capabilities du client sont stockées pour la session.
- `initialize` ne doit pas ouvrir de Location ni appeler un modèle.

### 3.2 `session/new`

**Requête** :

```ts
{
  cwd: string
  mcpServers?: McpServer[]
  additionalDirectories?: string[]
}
```

`McpServer` :

```ts
type McpServer =
  | { type: "stdio"; name: string; command: string; args: string[]; env: Record<string,string> }
  | { type: "http"; name: string; url: string; headers: Record<string,string> }
  | { type: "sse"; name: string; url: string; headers: Record<string,string> }
  | { type: "acp"; name: string; ... }
```

**Réponse** :

```ts
{
  sessionId: string
  configOptions: SessionConfigOption[]
}
```

**Comportement** :

1. valider `cwd` (absolu, existant, répertoire) ;
2. canoniser le chemin ;
3. créer la session Core avec `location.directory = cwd` ;
4. enregistrer les `mcpServers` pour la session ;
5. retourner l'ID et les options de modèle/agent.

**Erreurs** :

- `cwd` invalide → `InvalidParams` ;
- `cwd` non accessible → `InvalidParams` ;
- échec SQLite → `InternalError`.

### 3.3 `session/load`

**Requête** :

```ts
{
  sessionId: string
  cwd: string
  mcpServers?: McpServer[]
  additionalDirectories?: string[]
}
```

**Réponse** : `{}` (ou options de session).

**Comportement** :

1. charger la session depuis SQLite ;
2. vérifier que `cwd` correspond à la Location (ou à un projet déplacé, voir plus bas) ;
3. rejouer l'historique sous forme de `session/update` **avant** la réponse ;
4. rattacher les serveurs MCP ;
5. ne pas relancer de turn.

**Règles de replay** :

- les messages utilisateur/assistant sont rejoués dans l'ordre ;
- les tool calls sont rejoués comme `tool_call` + `tool_call_update` ;
- les images peuvent être omises si le client ne les supporte pas ;
- le replay est borné : pas plus de N messages (config, défaut 200) et pas plus de X tokens (config) ;
- un `_meta` indique `replay: true`.

### 3.4 `session/resume`

Comme `load`, mais sans replay (le client a déjà l'historique) :

- vérifie que la session existe ;
- rattache MCP ;
- retourne les options.

### 3.5 `session/list`

**Requête** :

```ts
{ cwd?: string; cursor?: string; limit?: number }
```

**Réponse** :

```ts
{
  sessions: Array<{ sessionId: string; cwd: string; title: string; updatedAt: string }>
  nextCursor?: string
}
```

**Règles** :

- `cwd` filtre les sessions de ce répertoire ;
- les sessions archivées sont exclues par défaut ;
- l'ordre est `updatedAt` décroissant ;
- la pagination est stable.

### 3.6 `session/prompt`

**Requête** :

```ts
{
  sessionId: string
  prompt: ContentBlock[]
}
```

`ContentBlock` :

```ts
type ContentBlock =
  | { type: "text"; text: string }
  | { type: "image"; data?: string; uri?: string; mimeType: string }
  | { type: "resource_link"; uri: string; name?: string; mimeType?: string }
  | { type: "resource"; resource: { uri: string; text?: string; blob?: string; mimeType?: string } }
```

**Réponse** :

```ts
{
  stopReason: "end_turn" | "max_tokens" | "max_turn_requests" | "refusal" | "cancelled"
  usage?: { inputTokens: number; outputTokens: number; totalTokens: number }
  _meta?: { "harsnake/usage"?: TokenLedger }
}
```

**Comportement** :

1. vérifier que la session est attachée et que `cwd` correspond ;
2. convertir les content blocks en prompt Harsnake ;
3. admettre le prompt (`Session.prompt`) ;
4. streamer les `session/update` ;
5. attendre la fin du turn ;
6. retourner `stopReason` et l'usage.

**Règles** :

- un seul prompt actif par session ; un second prompt est mis en file ou refusé (`SessionBusy`) ;
- `steer` est supporté si le client envoie un prompt pendant un turn (option `delivery`);
- un prompt vide est `InvalidParams` ;
- une image sans data/uri est `InvalidParams`.

### 3.7 `session/cancel`

Notification :

```ts
{ sessionId: string }
```

**Comportement** :

- `Session.interrupt(sessionId, { resume: false })` ;
- le prompt en cours retourne `stopReason: "cancelled"` ;
- les notifications déjà émises restent valides ;
- l'annulation est coopérative (5 s max).

### 3.8 `session/close`

Ferme l'attachement ACP :

- détache les MCP ;
- ne supprime pas la session ;
- libère l'Instance si plus aucune session ;
- une session fermée peut être reprise par `load`.

### 3.9 `session/delete`

Supprime la session et ses données :

- messages, parties, inbox, permissions, usage ;
- tool outputs orphelins ;
- journal d'événements de la session.

### 3.10 `session/fork`

**Requête** :

```ts
{ sessionId: string; cwd?: string; mcpServers?: McpServer[] }
```

**Comportement** :

- `Session.fork` jusqu'au dernier message stable ;
- nouvelle session avec `fork_session_id` ;
- retourne `sessionId` et options ;
- le fork ne copie pas les jobs en cours.

État : implémenté comme extension ACP Harsnake (`session/fork`), absente d'ACP v1
stable. Accepte `messageID`/`before` pour le point de fork.

### 3.11 `session/set_mode`

**Requête** :

```ts
{ sessionId: string; modeId: string }
```

**Comportement** :

- `modeId` = agent (`build`, `plan`, `explore`, custom) ;
- `Session.switchAgent` ;
- émet `current_mode_update` ;
- un agent inconnu → `InvalidParams`.

### 3.12 `session/set_config_option`

**Requête** :

```ts
{ sessionId: string; configId: string; value: string }
```

**Comportement** :

- `configId` = `model`, `reasoning_effort`, `variant` ;
- `model` = `provider/model#variant` ;
- `Session.switchModel` ou option de raisonnement ;
- émet `config_option_update` ;
- valeur inconnue → `InvalidParams`.

### 3.13 `authenticate`

Toujours une erreur `MethodNotFound` ou `AuthRequired` (pas d'auth).

## 4. Notifications `session/update`

### 4.1 Types supportés

| `sessionUpdate` | Source Core | Contenu |
| --- | --- | --- |
| `agent_message_chunk` | `session.text.delta` | texte |
| `agent_thought_chunk` | `session.reasoning.delta` | raisonnement |
| `tool_call` | `session.tool.input.started` / `session.tool.called` | id, nom, input, statut `pending` |
| `tool_call_update` | `session.tool.input.delta`, `progress`, `success`, `failed` | statut, output, erreur |
| `plan` | plan de l'agent (si utilisé) | étapes |
| `available_commands_update` | commandes/skills | liste |
| `current_mode_update` | `session.agent.selected` | mode |
| `config_option_update` | `session.model.selected` | modèle |
| `session_info_update` | titre, retry, compaction, usage | `_meta` |

### 4.2 Format

```json
{
  "jsonrpc": "2.0",
  "method": "session/update",
  "params": {
    "sessionId": "ses_...",
    "update": {
      "sessionUpdate": "agent_message_chunk",
      "content": { "type": "text", "text": "Hello" }
    }
  }
}
```

### 4.3 Règles

- Chaque delta est envoyé au plus une fois.
- Le texte final NE DOIT PAS être renvoyé en entier après les deltas.
- Un `tool_call` est émis avant ses `tool_call_update`.
- Un `tool_call_update` terminal (`completed`/`failed`) est émis une seule fois.
- Les notifications d'un sous-agent peuvent être émises si le client supporte `harsnake/child-session-updates`.

## 5. Permissions

### 5.1 Requête

```ts
{
  sessionId: string
  toolCall: {
    toolCallId: string
    title: string
    kind: "read" | "edit" | "execute" | "think" | "fetch" | "other"
    status: "pending"
    content?: ToolCallContent[]
    locations?: { path: string; line?: number }[]
  }
  options: Array<{
    optionId: string
    name: string
    kind: "allow_once" | "allow_always" | "reject_once" | "reject_always"
  }>
}
```

### 5.2 Réponse

```ts
{ outcome: { outcome: "selected"; optionId: string } }
```

ou

```ts
{ outcome: { outcome: "cancelled" } }
```

### 5.3 Mapping

| Option Harsnake | Option ACP |
| --- | --- |
| `once` | `allow_once` |
| `always` | `allow_always` |
| `reject` | `reject_once` |
| `reject_always` (optionnel) | `reject_always` |

- `allow_always` enregistre une approbation locale ;
- `reject_always` enregistre un refus local ;
- `cancelled` équivaut à un refus pour le tool call, mais ne tue pas la session.

### 5.4 Délai

- Pas de timeout imposé par défaut.
- Un timeout configurable peut être appliqué (`permissions.timeoutMs`, défaut 0 = infini).
- Un timeout produit un refus avec `reason: "timeout"`.

## 6. Capacités client optionnelles

### 6.1 Filesystem

Si `clientCapabilities.fs.readTextFile` / `writeTextFile` sont vrais :

- `read` peut appeler `fs/read_text_file` ;
- `write`/`edit` peuvent appeler `fs/write_text_file`.

Avantages :

- pas d'accès disque direct ;
- le client applique ses propres règles ;
- le `cwd` est géré par le client.

Inconvénients :

- aller-retour JSON-RPC ;
- pas de `stat`, `glob`, `grep` via ACP ;
- certaines capabilities sont partielles.

**Décision MVP** : Harsnake utilise son propre FS local sandboxé. La délégation ACP est une option, activée par config (`tools.fs = "local" | "client"`), et seulement si le client annonce `readTextFile` et `writeTextFile`.

### 6.2 Terminal

Paseo 0.18.2 annonce `terminal: true` (voir ADR-001). Donc :

- `shell` utilise `terminal/create`, `terminal/wait_for_exit`, `terminal/output`, `terminal/kill`, `terminal/release` ;
- le client gère le cycle de vie et l'affichage ;
- Harsnake garde la permission et la politique de commande ;
- un fallback local (`Bun.spawn`) existe si `terminal` est faux ou si `tools.shell.mode = "local"`.

**Décision MVP** : terminal ACP par défaut, fallback local. Pas de démon PTY.

### 6.3 Elicitation

Si `clientCapabilities.elicitation.form` existe :

- l'outil `question` peut être supporté plus tard ;
- MVP : `question` désactivé.

## 7. MCP

`session/new` et `session/load` reçoivent `mcpServers`.

- `stdio`, `http` supportés ;
- `sse` refusé (ou converti en HTTP) ;
- `acp` refusé ;
- les serveurs sont rattachés à la session, pas au process ;
- un changement de `mcpServers` dans `load` remplace la liste ;
- les erreurs de connexion sont non fatales.

## 8. Erreurs

### 8.1 JSON-RPC

| Code | Sens |
| --- | --- |
| `-32700` | parse error |
| `-32600` | invalid request |
| `-32601` | method not found |
| `-32602` | invalid params |
| `-32603` | internal error |
| `-32000` | application error |

### 8.2 Forme

```json
{
  "jsonrpc": "2.0",
  "id": 42,
  "error": {
    "code": -32602,
    "message": "Invalid cwd",
    "data": {
      "code": "INVALID_CWD",
      "retryable": false,
      "details": { "cwd": "/nope" }
    }
  }
}
```

### 8.3 Codes applicatifs

| Code | Sens |
| --- | --- |
| `SESSION_NOT_FOUND` | session inconnue |
| `SESSION_BUSY` | prompt déjà actif |
| `INVALID_CWD` | cwd invalide |
| `CWD_MISMATCH` | cwd ne correspond pas à la session |
| `MODEL_NOT_FOUND` | modèle inconnu |
| `PROVIDER_ERROR` | erreur provider |
| `PERMISSION_DENIED` | permission refusée |
| `CANCELLED` | annulé |
| `MCP_ERROR` | erreur MCP |
| `CONFIG_ERROR` | config invalide |
| `INTERNAL` | bug |

`retryable` indique si le client peut réessayer.

## 9. Logs et traces

- stderr uniquement ;
- format JSON optionnel (`--log-format json`) ;
- champs : `level`, `time`, `sessionID`, `turnID`, `stepID`, `toolCallID`, `event`, `durationMs` ;
- redaction : `authorization`, `apiKey`, `password`, `token`, `secret`, contenu de `request_secret` ;
- `--log-level` : `error|warn|info|debug|trace`.

## 10. Backpressure

- Chaque session a une queue de notifications bornée (config, défaut 10 000).
- Si la queue déborde :
  - le turn est interrompu avec `stopReason: "cancelled"` et une erreur `CLIENT_BACKPRESSURE` ;
  - le client doit se reconnecter/recharger.
- Un client lent ne doit pas faire gonfler la mémoire indéfiniment.

## 11. Versionnement

- `protocolVersion: 1` pour le MVP.
- Toute méthode ajoutée est additive.
- Un champ renommé casse la compatibilité → nouvelle version.
- Les extensions `_meta` sont préfixées et optionnelles.
- Le client peut ignorer une capability qu'il ne connaît pas.

## 12. Compatibilité Paseo

Paseo DOIT pouvoir :

1. lancer `harsnake acp` ;
2. `initialize` ;
3. `session/new` avec `cwd` et `mcpServers` ;
4. `session/prompt` et recevoir le stream ;
5. répondre aux permissions ;
6. `session/cancel` ;
7. `session/load` après redémarrage ;
8. éventuellement `session/list`, `fork`, `close`, `delete`.

### Checklist de test Paseo

- [x] Un prompt texte simple.
- [ ] Un prompt avec image.
- [ ] Un prompt avec `@fichier` / resource link.
- [ ] Un outil `read`.
- [x] Un outil `edit` avec permission.
- [ ] Un refus de permission.
- [x] Un `shell` via `terminal/create` + `wait_for_exit` + `output`.
- [ ] Un `shell` timeout avec `terminal/kill`.
- [ ] Un `shell` long annulé.
- [ ] Le fallback local sans terminal.
- [ ] Un `session/load`.
- [ ] Un `session/fork`.
- [ ] Un MCP stdio.
- [ ] Un MCP HTTP.
- [ ] Un changement de modèle.
- [ ] Un changement d'agent.
- [ ] Un crash du process et une reprise.

## 13. Critères d'acceptation

1. Aucune écriture non-JSON sur stdout.
2. `initialize` répond en < 100 ms.
3. `session/new` répond en < 500 ms (hors MCP).
4. `session/prompt` émet le premier `session/update` dès le premier delta.
5. `session/cancel` produit `stopReason: "cancelled"`.
6. Une permission refusée ne termine pas la session.
7. Un message de 8 Mio est refusé proprement.
8. Un client lent ne bloque pas les autres sessions.
9. Les erreurs contiennent un code stable.
10. Les logs ne contiennent aucun secret.

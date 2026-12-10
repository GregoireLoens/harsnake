# 20 — Mapping Core ↔ ACP

## 1. Méthodes ACP → services Core

| Méthode ACP | Service Core | Effet |
| --- | --- | --- |
| `initialize` | — | stocke les capabilities client |
| `session/new` | `Session.create` | crée la session, ouvre la Location |
| `session/load` | `Session.get` + `Session.log` | recharge et rejoue |
| `session/resume` | `Session.get` | recharge sans replay |
| `session/list` | `Session.list` | liste filtrée |
| `session/prompt` | `Session.prompt` | admet le prompt |
| `session/cancel` | `Session.interrupt` | annule |
| `session/close` | détache | libère MCP/Instance |
| `session/delete` | `Session.remove` | supprime |
| `session/fork` | `Session.fork` | fork |
| `session/set_mode` | `Session.switchAgent` | agent |
| `session/set_config_option` | `Session.switchModel` | modèle/variante |
| `authenticate` | — | non supporté |

## 2. Événements Core → `session/update`

| Événement Core | `sessionUpdate` | Notes |
| --- | --- | --- |
| `session.text.started` | — | crée la partie |
| `session.text.delta` | `agent_message_chunk` | texte |
| `session.text.ended` | — | clôt |
| `session.reasoning.started` | — | crée la partie |
| `session.reasoning.delta` | `agent_thought_chunk` | raisonnement |
| `session.reasoning.ended` | — | clôt |
| `session.tool.input.started` | `tool_call` | status `pending` |
| `session.tool.input.delta` | `tool_call_update` | input partiel (optionnel) |
| `session.tool.input.ended` | `tool_call_update` | input complet |
| `session.tool.called` | `tool_call_update` | status `in_progress` |
| `session.tool.progress` | `tool_call_update` | progression |
| `session.tool.success` | `tool_call_update` | status `completed` |
| `session.tool.failed` | `tool_call_update` | status `failed` |
| `session.step.started` | — | interne |
| `session.step.ended` | — | interne |
| `session.compaction.started` | `session_info_update` | `_meta` compaction |
| `session.compaction.ended` | `session_info_update` | `_meta` compaction |
| `session.compaction.failed` | `session_info_update` | `_meta` compaction |
| `session.retry.scheduled` | `session_info_update` | `_meta` retry |
| `session.agent.selected` | `current_mode_update` | agent |
| `session.model.selected` | `config_option_update` | modèle |
| `session.updated` | `session_info_update` | titre |
| `session.idle` | fin de prompt | `stopReason` |
| `session.usage.recorded` | `_meta` usage | ledger |

## 3. États

| État Core | État ACP |
| --- | --- |
| `idle` | prompt terminé |
| `busy` | prompt en cours |
| `compacting` | `session_info_update` + `_meta` |
| `waiting_permission` | requête `session/request_permission` |
| `interrupted` | `stopReason: "cancelled"` |
| `archived` | exclu de `list` |
| `deleted` | `SESSION_NOT_FOUND` |

## 4. Permissions

| Core | ACP |
| --- | --- |
| `permission.asked` | `session/request_permission` |
| `reply once` | `allow_once` |
| `reply always` | `allow_always` |
| `reply reject` | `reject_once` |
| `cancelled` | `outcome: "cancelled"` |

### Tool call content

```ts
{
  toolCallId: callID,
  title: description,
  kind: "read" | "edit" | "execute" | "fetch" | "other",
  status: "pending",
  content: [
    { type: "content", content: { type: "text", text: "..." } },
    { type: "diff", path, oldText, newText }
  ],
  locations: [{ path, line? }]
}
```

## 5. Config options

| `configId` | Valeurs | Effet |
| --- | --- | --- |
| `model` | `provider/model#variant` | `Session.switchModel` |
| `reasoning_effort` | `low`, `medium`, `high` | option de step |
| `variant` | nom de variante | modèle |
| `mode` | agent | `set_mode` (séparé) |

`session/new` retourne `configOptions` avec :

- modèle courant ;
- agents disponibles ;
- effort de raisonnement ;
- variantes.

## 6. Modes

| `modeId` | Agent |
| --- | --- |
| `build` | build |
| `plan` | plan |
| `explore` | explore |
| custom | config |

`current_mode_update` est émis après un changement.

## 7. Commandes et skills

`available_commands_update` liste :

- commandes slash ;
- skills ;

```ts
{
  availableCommands: [
    { name: "review", description: "Review the current diff" },
    { name: "skill:docs", description: "Load the docs skill" }
  ]
}
```

Un prompt `/review` est résolu par le catalogue.

## 8. Contenu

| ACP | Core |
| --- | --- |
| `text` | `UserData.text` |
| `image` | `FileRef` média |
| `resource_link` | `FileRef` |
| `resource` texte | `SyntheticData` ou texte |
| `resource` blob | `FileRef` |

## 8.1 Outils et capabilities client

| Outil | Source | Détail |
| --- | --- | --- |
| `shell` | ACP `terminal/*` (défaut) | `create` → `wait_for_exit` → `output` → `release` |
| `shell` fallback | `Bun.spawn` | si `terminal: false` ou `mode = "local"` |
| `read`/`write`/`edit` | FS local (défaut) | `tools.fs = "client"` opt-in |
| `glob`/`grep` | FS local | pas d'équivalent ACP |

Un `tool_call` de type `shell` PEUT inclure le terminal dans `content` :

```ts
{ type: "terminal", terminalId }
```

Cela permet au client d'afficher la commande et sa sortie pendant l'exécution. Le terminal est libéré après `output` final.

## 9. Annulation

| Événement | ACP |
| --- | --- |
| `session/cancel` | `Session.interrupt` |
| outil interrompu | `tool_call_update` `failed` |
| turn interrompu | `stopReason: "cancelled"` |
| shutdown | pas de réponse (process mort) |

## 10. Erreurs

| Core | ACP |
| --- | --- |
| `SessionNotFound` | `SESSION_NOT_FOUND` |
| `Busy` | `SESSION_BUSY` |
| `InvalidCwd` | `INVALID_CWD` |
| `ModelNotFound` | `MODEL_NOT_FOUND` |
| `ProviderError` | `PROVIDER_ERROR` |
| `PermissionDenied` | `PERMISSION_DENIED` |
| `Cancelled` | `CANCELLED` |
| `McpError` | `MCP_ERROR` |
| `ContextOverflow` | `CONTEXT_OVERFLOW` |

## 11. Cycle d'un prompt

```text
ACP session/prompt
  │
  ├─ Session.prompt
  │    ├─ session.inbox.enqueued
  │    └─ wake
  │
  ├─ Session.log / Bus
  │    ├─ text.delta  → agent_message_chunk
  │    ├─ tool.called → tool_call
  │    ├─ tool.success→ tool_call_update
  │    └─ idle        → prompt response
  │
  └─ PromptResponse { stopReason, usage }
```

## 12. Cycle d'une permission

```text
tool call
  │
  ├─ policy = ask
  ├─ Permission.ask
  │    ├─ permission.asked
  │    └─ session/request_permission
  │
  ├─ client response
  │    ├─ allow_once → exécution
  │    ├─ allow_always → approbation + exécution
  │    └─ reject → tool error
  │
  └─ permission.replied
```

## 13. Critères d'acceptation

1. Chaque méthode ACP a un service Core.
2. Chaque événement visible a un mapping.
3. Un événement inconnu est ignoré, pas un crash.
4. Une permission refusée produit un tool error.
5. Un cancel produit `cancelled`.
6. Un load rejoue l'historique.
7. Les modes/modèles sont émis.
8. Les commandes sont listées.
9. Les erreurs sont mappées.
10. Aucun événement n'est dupliqué.

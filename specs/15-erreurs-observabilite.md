# 15 — Erreurs et observabilité

## 1. Taxonomie

```ts
type HarsnakeError =
  | ConfigError
  | AcpError
  | SessionError
  | ProviderError
  | ToolError
  | PermissionError
  | StorageError
  | McpError
  | CancelledError
  | TimeoutError
  | InternalError
```

Chaque erreur a :

```ts
{
  code: string
  message: string
  retryable: boolean
  details?: Record<string, unknown>
  cause?: unknown
}
```

## 2. Erreurs ACP

| Code | HTTP-like | Sens |
| --- | --- | --- |
| `PARSE_ERROR` | -32700 | JSON invalide |
| `INVALID_REQUEST` | -32600 | requête malformée |
| `METHOD_NOT_FOUND` | -32601 | méthode inconnue |
| `INVALID_PARAMS` | -32602 | params invalides |
| `INTERNAL` | -32603 | bug |
| `SESSION_NOT_FOUND` | -32001 | session inconnue |
| `SESSION_BUSY` | -32002 | turn actif |
| `INVALID_CWD` | -32003 | cwd invalide |
| `CWD_MISMATCH` | -32004 | cwd ne correspond pas |
| `MODEL_NOT_FOUND` | -32005 | modèle |
| `PROVIDER_ERROR` | -32006 | provider |
| `PERMISSION_DENIED` | -32007 | permission |
| `CANCELLED` | -32008 | annulé |
| `MCP_ERROR` | -32009 | MCP |
| `CONFIG_ERROR` | -32010 | config |
| `CONTEXT_OVERFLOW` | -32011 | contexte |
| `CLIENT_BACKPRESSURE` | -32012 | client trop lent |

## 3. Erreurs provider

| Code | Retry |
| --- | --- |
| `PROVIDER_AUTH` | non |
| `PROVIDER_RATE_LIMIT` | oui |
| `PROVIDER_QUOTA` | non |
| `PROVIDER_CONTEXT_OVERFLOW` | non (compacter) |
| `PROVIDER_INVALID_REQUEST` | non |
| `PROVIDER_CONTENT_POLICY` | non |
| `PROVIDER_INTERNAL` | oui |
| `PROVIDER_TRANSPORT` | oui |
| `PROVIDER_TIMEOUT` | oui |
| `PROVIDER_INVALID_OUTPUT` | oui (limité) |

## 4. Erreurs outil

| Code | Sens |
| --- | --- |
| `TOOL_INVALID_INPUT` | schéma |
| `TOOL_NOT_FOUND` | outil inconnu |
| `TOOL_PERMISSION_DENIED` | refus |
| `TOOL_CANCELLED` | annulation |
| `TOOL_TIMEOUT` | timeout |
| `TOOL_OUTPUT_TOO_LARGE` | sortie |
| `TOOL_EXECUTION_FAILED` | échec |
| `TOOL_UNSUPPORTED` | non supporté |

Une erreur d'outil est renvoyée au modèle comme résultat, pas comme exception.

## 5. Erreurs de stockage

| Code | Sens |
| --- | --- |
| `DB_BUSY` | verrou |
| `DB_CORRUPT` | intégrité |
| `DB_MIGRATION_FAILED` | migration |
| `DB_IO` | disque |
| `BLOB_MISSING` | blob |
| `TOOL_OUTPUT_MISSING` | fichier |

## 6. Retry

### Règles

- provider : 3 tentatives max ;
- MCP : 3 tentatives max ;
- outil : pas de retry automatique sauf idempotent ;
- stockage : pas de retry silencieux ;
- ACP : pas de retry, le client décide.

### Backoff

- 1 s, 2 s, 4 s ;
- jitté ;
- respect de `retry-after`.

## 7. Logs

### Format texte

```text
2026-12-10T21:00:00.000Z INFO  session=ses_... step=1 event=turn.start
```

### Format JSON

```json
{
  "time": "2026-12-10T21:00:00.000Z",
  "level": "info",
  "sessionID": "ses_...",
  "turnID": "turn_...",
  "stepID": "step_...",
  "event": "turn.start",
  "durationMs": 12
}
```

### Niveaux

- `error` : erreur non récupérable ;
- `warn` : fallback, retry, MCP down ;
- `info` : cycle de vie ;
- `debug` : ledger, décisions ;
- `trace` : deltas, requêtes (jamais en prod).

### Redaction

- `authorization`, `apiKey`, `api_key`, `token`, `password`, `secret`, `key` ;
- query `auth_token` ;
- headers MCP ;
- contenu de `request_secret`.

## 8. Métriques

### Compteurs

- `sessions.created` ;
- `turns.started`, `turns.succeeded`, `turns.failed`, `turns.cancelled` ;
- `steps.started`, `steps.failed` ;
- `tools.calls`, `tools.errors`, `tools.denied` ;
- `provider.requests`, `provider.retries`, `provider.errors` ;
- `mcp.connections`, `mcp.errors` ;
- `compactions.started`, `compactions.failed`.

### Histogrammes

- durée turn/step ;
- temps au premier token ;
- taille des tool outputs ;
- tokens par section ;
- cache hit.

### Exposition

MVP : logs JSON + fichier `metrics.jsonl` optionnel.
Phase 2 : endpoint local désactivé par défaut (pas de port au MVP).

## 9. Token ledger

Voir `09`. Loggué à chaque step :

```json
{
  "event": "token.ledger",
  "sessionID": "ses_...",
  "step": 3,
  "model": "qwen-coder",
  "sections": { "system": 620, "tools": 1100, "history": 12000 },
  "input": 18000,
  "output": 1200,
  "cacheRead": 9000,
  "budget": 27000
}
```

## 10. Debug

### CLI

```bash
harsnake acp --log-level debug
HARSNAKE_LOG_LEVEL=trace harsnake acp
```

### Fichiers

- `~/.local/state/harsnake/logs/harsnake.log` ;
- rotation 10 Mo × 5 ;
- suppression après 7 jours.

### Commandes internes (phase 2)

- `harsnake debug config` ;
- `harsnake debug db` ;
- `harsnake debug tokens` ;
- jamais sur stdout en mode ACP.

## 11. Santé

- `initialize` répond ;
- SQLite accessible ;
- au moins un provider configuré ;
- le disque a de l'espace ;
- un échec de santé est un `warn`, pas un crash.

## 12. Corrélation

Chaque turn/step/tool call a un ID :

- `sessionID` ;
- `turnID` (`turn_<ulid>`) ;
- `stepID` (`step_<ulid>`) ;
- `callID` (provider/tool).

Ces IDs apparaissent dans les logs et les événements ACP `_meta`.

## 13. Erreurs non récupérables

- config invalide ;
- migration échouée ;
- base corrompue ;
- stdout fermé ;
- version ACP incompatible.

Le process écrit l'erreur sur stderr et sort avec un code non nul.

## 14. Critères d'acceptation

1. Toute erreur ACP a un code stable.
2. Un retry provider respecte le backoff.
3. Un outil en erreur ne crash pas le turn.
4. Les logs ne contiennent aucun secret.
5. Le ledger est émis à chaque step.
6. Un crash est corrélé à une session.
7. Un client lent produit `CLIENT_BACKPRESSURE`.
8. Une base corrompue refuse de démarrer.
9. Les métriques sont exploitables.
10. Le debug ne pollue pas stdout.

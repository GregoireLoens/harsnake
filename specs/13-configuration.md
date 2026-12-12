# 13 — Configuration

## 1. Fichiers

| Chemin | Portée |
| --- | --- |
| `~/.config/harsnake/config.jsonc` | global utilisateur |
| `<cwd>/.harsnake/config.jsonc` | projet |
| `--config <path>` | explicite |
| `HARSNAKE_CONFIG_CONTENT` | inline (tests) |

- JSONC (commentaires, virgules finales).
- Validation par Effect Schema.
- Champs inconnus ignorés avec warning.
- Rechargement à chaud quand le fichier change (debounce 200 ms).

## 2. Précédence

Du plus bas au plus haut :

1. défauts ;
2. config globale ;
3. config projet ;
4. `--config` ;
5. `HARSNAKE_CONFIG_CONTENT` ;
6. variables d'environnement ;
7. arguments CLI (`--model`, `--log-level`).

Les permissions et les providers sont **fusionnés** ; les scalaires sont remplacés.

## 3. Schéma

```jsonc
{
  "$schema": "https://harsnake.dev/config.schema.json",

  "model": "local/qwen-coder",
  "core": { "profile": "lean" },
  "codemode": { "enabled": false },
  "agent": "build",

  "providers": {
    "local": {
      "type": "openai-compatible",
      "baseURL": "http://127.0.0.1:8000/v1",
      "apiKey": "none",
      "models": {
        "qwen-coder": {
          "id": "Qwen/Qwen2.5-Coder-32B-Instruct",
          "context": 32768,
          "output": 8192,
          "tokenizer": "qwen",
          "toolFormat": "openai",
          "reasoning": "separate",
          "supportsTools": true
        }
      }
    }
  },

  "agents": {
    "build": {
      "model": "local/qwen-coder",
  "core": { "profile": "lean" },
  "codemode": { "enabled": false },
      "tools": ["read", "glob", "grep", "edit", "write", "shell"],
      "maxSteps": 50
    },
    "explore": {
      "model": "local/qwen-coder",
  "core": { "profile": "lean" },
  "codemode": { "enabled": false },
      "tools": ["read", "glob", "grep"],
      "maxSteps": 20
    }
  },

  "permissions": [
    { "action": "read", "resource": "*", "effect": "allow" },
    { "action": "read", "resource": "*.env", "effect": "ask" },
    { "action": "edit", "resource": "*", "effect": "ask" },
    { "action": "shell", "resource": "*", "effect": "ask" }
  ],

  "tools": {
    "read": { "maxLines": 200, "maxBytes": 262144 },
    "grep": { "maxMatches": 50 },
    "glob": { "maxFiles": 500 },
    "shell": { "mode": "auto", "maxOutputChars": 8000, "timeoutMs": 120000 },
    "fs": { "mode": "local" },
    "task": { "maxDepth": 2, "maxSummaryChars": 2000 }
  },

  "context": {
    "maxInput": 27000,
    "reserveOutput": 4000,
    "compaction": {
      "trigger": 0.72,
      "hard": 0.85,
      "keepTokens": 4000,
      "model": "local/qwen-coder"
    }
  },

  "mcp": {
    "enabled": true,
    "allow": ["*"],
    "servers": {}
  },

  "storage": {
    "path": "~/.local/share/harsnake/harsnake.db",
    "toolOutputRetentionDays": 7,
    "eventRetentionDays": 30
  },

  "logging": {
    "level": "info",
    "format": "text",
    "redact": true
  },

  "acp": {
    "maxMessageBytes": 8388608,
    "notificationQueue": 10000
  }
}
```

### 3.1 Outils

| Champ | Valeurs | Défaut |
| --- | --- | --- |
| `tools.shell.mode` | `auto`, `client`, `local` | `auto` |
| `tools.fs.mode` | `local`, `client` | `local` |
| `tools.web.enabled` | booléen | `false` |

- `auto` : terminal ACP si `clientCapabilities.terminal === true`, sinon local.
- `client` : force ACP (erreur si non supporté).
- `local` : force `Bun.spawn` / FS local.

Paseo 0.18.2 annonce `terminal: true` et `fs.*: false` (ADR-001). Le défaut effectif est donc : **shell client, FS local**.

### 3.2 Code Mode

| Champ | Valeurs | Défaut |
| --- | --- | --- |
| `codemode.enabled` | booléen | `false` |
| `codemode.agents` | booléen | `false` |

- `enabled` active le mode full Core : `path`, `Bun`, REPL persistant, `timeout`/`background`.
- `agents` active `agent()`/`llm()` dans les scripts ; il exige `codemode.enabled`.
- Variables : `HARSNAKE_CODEMODE`, `HARSNAKE_CODEMODE_AGENTS`.

## 4. Providers

### 4.1 Champs

| Champ | Requis | Défaut |
| --- | --- | --- |
| `type` | oui | `openai-compatible` |
| `baseURL` | oui | — |
| `apiKey` | non | env |
| `headers` | non | `{}` |
| `models` | oui | — |
| `timeoutMs` | non | 120000 |
| `retry` | non | 3 tentatives |

### 4.2 Modèle

| Champ | Requis | Défaut |
| --- | --- | --- |
| `id` | oui | — |
| `context` | oui | 32768 |
| `output` | non | 4096 |
| `tokenizer` | non | `approx` |
| `toolFormat` | non | `openai` |
| `reasoning` | non | `none` |
| `supportsTools` | non | `true` |
| `supportsImages` | non | `false` |
| `supportsParallelTools` | non | `false` |
| `temperature` | non | 0.2 |
| `topP` | non | 1 |
| `maxOutput` | non | `output` |

## 5. Agents

```jsonc
{
  "agents": {
    "build": {
      "model": "...",
      "system": "optional additional instructions",
      "tools": ["read", "write", "edit", "glob", "grep", "shell", "task", "skill", "mcp"],
      "permissions": [],
      "maxSteps": 50,
      "hidden": false
    }
  }
}
```

Agents intégrés :

| ID | Mode | Outils |
| --- | --- | --- |
| `build` | primary | tous |
| `explore` | subagent | read, glob, grep |
| `plan` | primary | read, glob, grep |
| `general` | subagent | tous sauf task/question |

## 6. Permissions

Voir `11`. Règles :

- tableau ordonné ;
- dernière correspondance ;
- `deny` prioritaire ;
- `ask` par défaut pour les actions sensibles.

## 7. Contexte

```jsonc
{
  "context": {
    "maxInput": 27000,
    "reserveOutput": 4000,
    "systemMax": 800,
    "toolsMax": 1500,
    "instructionsMax": 1500,
    "skillsMax": 500,
    "mcpMax": 800,
    "summaryMax": 2000,
    "toolOutputMax": 1500
  }
}
```

Les valeurs sont des tokens estimés.

## 8. MCP

Voir `12`.

## 9. Stockage

- `path` : chemin de la base ;
- `toolOutputRetentionDays` : 7 ;
- `eventRetentionDays` : 30 ;
- `blobRetention` : quand plus référencé ;
- `backup` : manuel.

## 10. Logging

```jsonc
{
  "logging": {
    "level": "info",
    "format": "text",
    "redact": true,
    "file": "~/.local/state/harsnake/harsnake.log"
  }
}
```

- `text` ou `json` ;
- stderr + fichier optionnel ;
- redaction active par défaut ;
- `debug` loggue le ledger, pas les secrets.

## 11. ACP

```jsonc
{
  "acp": {
    "maxMessageBytes": 8388608,
    "notificationQueue": 10000,
    "permissionTimeoutMs": 0
  }
}
```

## 12. Variables d'environnement

| Variable | Effet |
| --- | --- |
| `HARSNAKE_CONFIG` | fichier explicite |
| `HARSNAKE_CONFIG_CONTENT` | config inline |
| `HARSNAKE_DB` | base |
| `HARSNAKE_MODEL` | modèle par défaut |
| `HARSNAKE_LOG_LEVEL` | niveau |
| `HARSNAKE_LOG_FORMAT` | format |
| `HARSNAKE_HOME` | répertoire data |
| `OPENAI_API_KEY` | clé provider OpenAI-compatible |
| `DEEPSEEK_API_KEY`, `DASHSCOPE_API_KEY`, etc. | clés providers |

Les variables de providers sont résolues par `${VAR}` dans la config.

## 13. Rechargement

- watcher sur le fichier de config ;
- rechargement à chaud ;
- les changements de modèle/agent s'appliquent aux **nouveaux** steps ;
- un provider modifié est recréé ;
- une config invalide conserve l'ancienne et logue une erreur.

## 14. Exemple local

```jsonc
{
  "model": "vllm/qwen",
  "providers": {
    "vllm": {
      "type": "openai-compatible",
      "baseURL": "http://127.0.0.1:8000/v1",
      "apiKey": "none",
      "models": {
        "qwen": {
          "id": "Qwen/Qwen2.5-Coder-32B-Instruct",
          "context": 32768,
          "output": 8192,
          "tokenizer": "qwen",
          "toolFormat": "openai",
          "reasoning": "separate"
        }
      }
    }
  },
  "context": { "maxInput": 27000, "reserveOutput": 4000 }
}
```

## 15. Exemple cloud open source

```jsonc
{
  "model": "deepseek/chat",
  "providers": {
    "deepseek": {
      "type": "openai-compatible",
      "baseURL": "https://api.deepseek.com/v1",
      "apiKey": "${DEEPSEEK_API_KEY}",
      "models": {
        "chat": {
          "id": "deepseek-chat",
          "context": 65536,
          "output": 8192,
          "tokenizer": "deepseek",
          "toolFormat": "openai",
          "reasoning": "separate"
        }
      }
    }
  }
}
```

## 16. Critères d'acceptation

1. Une config invalide ne démarre pas.
2. Une config projet surcharge la globale.
3. Les permissions sont fusionnées.
4. Un provider local fonctionne.
5. Un changement de modèle s'applique au step suivant.
6. Les secrets ne sont pas loggés.
7. Les valeurs par défaut tiennent dans un 32k.
8. Le rechargement ne coupe pas un turn.
9. `HARSNAKE_DB` fonctionne.
10. La config est documentée par un JSON Schema.

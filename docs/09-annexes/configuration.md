# Référence de configuration

## 1. Fichiers

| Fichier | Portée |
| --- | --- |
| `/etc/opencode/opencode.json[c]` | système (Linux) |
| `/Library/Application Support/opencode/opencode.json[c]` | système (macOS) |
| `C:\ProgramData\opencode\opencode.json[c]` | système (Windows) |
| `~/.config/opencode/opencode.json[c]` | global |
| `~/.config/opencode/project/<projectID>/` | overlay projet (flag) |
| `.opencode/opencode.json[c]` | projet (marche depuis cwd) |
| `opencode.json[c]` | projet (marche depuis cwd) |
| `.claude/`, `.agents/` | compatibilité instructions/skills |
| `--config <fichier>` | explicite |
| `OPENCODE_CONFIG_CONTENT` | inline |

## 2. Clés de `Config.Info`

| Clé | Type | Défaut / notes |
| --- | --- | --- |
| `$schema` | string | référence JSON Schema |
| `shell` | string | shell par défaut |
| `model` | `provider/model[#variant]` | modèle par défaut |
| `default_agent` | string | `build` |
| `update` | `disable\|notify\|auto` | politique de mise à jour |
| `share` | `manual\|auto\|disabled` | surface historique |
| `enterprise.url` | string | service d'entreprise |
| `username` | string | affichage/télémétrie |
| `timezone` | IANA | fuseau des schedules |
| `automations` | bool | `true` |
| `permissions` | `Permission.Rule[]` | règles ordonnées |
| `policies` | `ConfigPolicy.Info[]` | `provider.use`, `tool.use`… |
| `agents` | record | agents |
| `commands` | record | commandes slash |
| `snapshots` | bool | undo/revert |
| `watcher` | objet | surveillance fichiers |
| `formatter` | objet | formatters |
| `lsp` | objet | config LSP (pas de runtime Core) |
| `media` | objet | médias |
| `tool_output` | objet | troncature |
| `mcp` | objet | serveurs MCP |
| `compaction` | objet | `auto`, `background`, `keep.tokens`, `buffer` |
| `skills` | string[] | chemins/URLs |
| `instructions` | string[] | instructions |
| `references` | objet | sources externes |
| `websearch` | sélection | provider |
| `plugins` | directives | plugins |
| `worktree` | objet | worktrees |
| `warming` | objet | sessions chaudes (`false`) |
| `providers` | record | providers/modèles |
| `identities` | record | identités (flag) |
| `experimental` | objet | flags |

## 3. Variables d'environnement

| Variable | Effet |
| --- | --- |
| `OPENCODE_CONFIG` | fichier de config explicite |
| `OPENCODE_CONFIG_CONTENT` | config inline |
| `OPENCODE_CONFIG_DIR` | répertoire global |
| `OPENCODE_DB` | chemin de base |
| `OPENCODE_PASSWORD` | mot de passe client |
| `OPENCODE_SERVER_PASSWORD` | ancien nom |
| `OPENCODE_FLAGS` | flags (`all`, `-clé`, liste) |
| `OPENCODE_CHANNEL` | canal |
| `OPENCODE_TUI_CHANNEL` | canal de stockage TUI |
| `OPENCODE_CLI_NAME` | nom racine CLI |
| `OPENCODE_TS_BIN` | binaire TS pour CLI Rust |
| `OPENCODE_PTY_SOCKET_DIR` | sockets PTY |
| `OPENCODE_BROWSER_ALLOW_PRIVATE_LAN` | autorise le LAN navigateur |
| `OPENCODE_SSH_ASKPASS_PORT` | helper SSH |
| `OPENCODE_DRIVE` | simulation TUI |
| `OPENCODE_STORY` | storybook TUI |
| `OPENCODE_ROUTE` | route TUI |
| `OPENCODE_FAST_BOOT` | boot TUI rapide |
| `XDG_CONFIG_HOME` | config |
| `XDG_DATA_HOME` | données |
| `XDG_STATE_HOME` | état |
| `XDG_CACHE_HOME` | cache |

## 4. Variables de providers (exemples)

`OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GOOGLE_API_KEY`, `AZURE_OPENAI_*`, `AWS_*`, `CLOUDFLARE_*`, `VERCEL_TOKEN`, `GITHUB_TOKEN`, `GITLAB_TOKEN`, `OPENROUTER_API_KEY`, `DEEPSEEK_API_KEY`, `XAI_API_KEY`, `MISTRAL_API_KEY`, etc.

Les noms exacts sont définis par chaque adaptateur `@opencode/ai` et la config `providers.<id>.options`.

## 5. Service local

Fichier : `~/.local/state/opencode/service.json` (ou `service-<canal>.json`).

| Clé | Rôle |
| --- | --- |
| `disabled` | désactive le service managé |
| `remote` | URL distante |
| `remoteAccepted` | acceptation |
| `hostname` | hôte d'écoute |
| `port` | port (`0xC0DE` par défaut) |
| `password` | mot de passe local |
| `cors` | origines |
| `env` | variables |

## 6. Policies

```jsonc
{
  "experimental": {
    "policies": [
      { "effect": "deny", "action": "provider.use", "resource": "openai" },
      { "effect": "allow", "action": "tool.use", "resource": "shell:git *" }
    ]
  }
}
```

Actions : `provider.use`, `tool.use`, `integration.connect`, `integration.use`, `mcp.use`, `skill.use`, `plugin.use`, `websearch.use`.

## 7. Permissions

```jsonc
{
  "permissions": [
    { "action": "read", "resource": "src/**", "effect": "allow" },
    { "action": "edit", "resource": "*.env", "effect": "ask" },
    { "action": "shell", "resource": "*", "effect": "ask" }
  ]
}
```

Dernière correspondance gagne ; `deny` l'emporte ; `ask` par défaut.

## 8. Compaction

```jsonc
{
  "compaction": {
    "auto": true,
    "background": true,
    "keep": { "tokens": 20000 },
    "buffer": "20%"
  }
}
```

## 9. MCP

```jsonc
{
  "mcp": {
    "docs": { "type": "remote", "url": "https://example.com/mcp" },
    "local": { "type": "local", "command": ["node", "server.js"] }
  }
}
```

## 10. Plugins

```jsonc
{
  "plugins": [
    "opencode-plugin-example",
    { "name": "./plugins/local.ts", "options": { "foo": true } }
  ]
}
```

## 11. Précédence

Du plus bas au plus haut :

1. policies managées ;
2. documents d'intégration ;
3. `.well-known` ;
4. global ;
5. explicite ;
6. fichiers projet ;
7. `.opencode/` projet ;
8. overlay projet ;
9. `OPENCODE_CONFIG_CONTENT` ;
10. réglages managés (système, MDM, registre).

## 12. Diagnostics

- clés inconnues ignorées ;
- clés obsolètes migrées avec diagnostic ;
- `GET /api/config` expose la config effective ;
- les erreurs de schéma apparaissent dans les logs et les réponses d'erreur.

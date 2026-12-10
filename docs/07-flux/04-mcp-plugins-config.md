# Flux : MCP, plugins et configuration

## 1. Démarrage d'un serveur MCP

```text
Config / plugin / well-known
  │ mcp.<name>
  ▼
Mcp.Service
  │ policy mcp.use
  ▼
McpPool
  │ cible stdio / HTTP / socket
  ▼
Lifecycle Starting
  │ initialize
  ▼
Idle (outils/resources/prompts)
```

- échec → backoff `2s·4^n`, max 6 ;
- auth requise → `NeedsAuth` ;
- outils retenus en cas d'échec ;
- événement `mcp.status.changed`.

## 2. Appel d'un outil MCP

1. le modèle appelle un outil `server__tool` ;
2. le registre résout l'outil MCP ;
3. permission `mcp` ;
4. policy `mcp.use` ;
5. `McpPool` appelle le serveur ;
6. résultat normalisé ;
7. événement `session.tool.success`.

Un outil MCP durable peut être un job.

## 3. Ressources et prompts

- `list_mcp_resources` / `read_mcp_resource` ;
- ressources exposées par `/api/mcp/resource` ;
- prompts listables ;
- skills MCP (`Origin`).

Une ressource est une donnée non fiable : ne pas l'injecter sans limite.

## 4. OAuth MCP

```text
NeedsAuth
  │ mcp.connect
  ▼
découverte OAuth
  │ DCR + PKCE
  ▼
navigateur
  │ callback
  ▼
credential stocké
  │ reconnect
  ▼
Idle
```

Les tokens sont dans `credential`, jamais dans les logs.

## 5. Plugin serveur

```text
Config / npm / .opencode/plugin
  │ résolution
  ▼
PluginHost
  │ contexte
  ▼
Plugin.activate
  │ registres (agents, tools, commands…)
  ▼
awaitActivation
  │ les handlers voient les contributions
  ▼
exécution
```

Un changement de config ou de version crée une génération ; l'ancienne est fermée.

## 6. Rechargement de config

```text
fichier modifié
  │ watcher
  ▼
Config.reload (debounce)
  │ renormalisation, fusion
  ▼
config.updated
  │
  ├─ Provider/Model se recomposent
  ├─ Agent/Command se rechargent
  ├─ MCP se reconnecte
  ├─ Skills se redécouvrent
  └─ Plugins de config se réappliquent
```

Un handler qui tient l'ancien état le termine ; les nouvelles lectures voient le nouveau.

## 7. Plugin GUI

```text
Plugin serveur avec features.gui
  │ bundle ./gui-experimental
  ▼
Desktop main host
  │ evaluateMain (new Function)
  ▼
bridge vers fenêtres
  │ pluginDefinition
  ▼
plugin-gui-machine
  │ timeout 10 s
  ▼
contributions (commands, panels, slots…)
```

Un échec isole le plugin ; les autres restent actifs.

## 8. Plugin browser

```text
outil browser.*
  │ permission / grant
  ▼
BrowserConnection.attach (version 4)
  │ événements control
  ▼
desktop CDP
  │ tabs, snapshot, evaluate…
  ▼
résultat validé
```

- egress policy ;
- pas de rejeu automatique ;
- données de page non fiables ;
- tunnel via RPC authentifié.

## 9. Configuration d'un plugin

- `plugins` dans la config ;
- options passées au plugin ;
- identifiants préfixés ;
- stockage scopé ;
- mise à jour npm ;
- `plugin.updated`.

## 10. Défaillances

| Étape | Échec | Conséquence |
| --- | --- | --- |
| MCP start | timeout | `Failed`, backoff |
| MCP auth | OAuth | `NeedsAuth` |
| outil MCP | erreur | résultat d'erreur |
| plugin load | exception | plugin `failed`, autres actifs |
| config reload | fichier invalide | diagnostic, ancienne config conservée |
| GUI bundle | évaluation | plugin isolé |

## 11. Invariants

1. Une policy est appliquée avant la connexion.
2. Un serveur MCP en échec ne bloque pas les autres.
3. Un plugin en échec ne bloque pas les autres.
4. Une config invalide ne doit pas casser la session en cours.
5. Un bundle GUI non sandboxé doit être aussi fiable que le serveur.
6. Un outil MCP reste soumis aux permissions.

## 12. Fichiers de référence

- `packages/core/src/mcp/*`.
- `packages/core/src/plugin/*`, `config/plugin/*`.
- `packages/core/src/config.ts`, `config/discovery.ts`, `config/normalize.ts`.
- `packages/desktop/src/main/plugin/host.ts`.
- `packages/app/src/runtime/plugin/*`.
- `packages/plugin-browser/src/*`.
- `specs/v2/catalog-config-plugin-lifecycle.md`, `specs/v2/provider-policy.md`.

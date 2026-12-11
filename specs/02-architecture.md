# 02 — Architecture

## 1. Vue d'ensemble

```text
┌──────────────────────────────────────────────────────────────┐
│ Client ACP (Paseo)                                           │
│  - lance le process                                          │
│  - fournit cwd, mcpServers, capabilities                     │
│  - affiche le stream, répond aux permissions                 │
└───────────────────────────┬──────────────────────────────────┘
                            │ stdio JSON-RPC (NDJSON)
┌───────────────────────────▼──────────────────────────────────┐
│ Harsnake process                                             │
│                                                              │
│  src/main.ts          point d'entrée, stdout purity          │
│  src/acp/             serveur ACP, sessions, traduction      │
│  src/host/            CoreHost, globals, instances           │
│  src/agent/           runner, prompt, compaction, tokens     │
│  src/tools/           registre et outils                     │
│  src/providers/       OpenAI-compatible, profils             │
│  src/store/           SQLite, tool outputs, blobs            │
│  src/mcp/             client MCP                             │
│  src/config/          config, env, précédence                │
│  src/observability/   logs, métriques, token ledger          │
└───────────────────────────┬──────────────────────────────────┘
                            │ services Effect
┌───────────────────────────▼──────────────────────────────────┐
│ Core OpenCode (dépendance)                                   │
│  Session · SessionExecution · Bus · Tool · Provider ·        │
│  Model · Permission · Config · MCP · Snapshot · SQLite       │
└──────────────────────────────────────────────────────────────┘
```

## 2. Processus

### 2.1 Un process par agent

- Le client lance `harsnake acp`.
- Le process lit stdin, écrit stdout, logue sur stderr.
- Il ne se détache jamais, n'ouvre aucun port, ne forke pas de service.
- Il meurt quand stdin se ferme ou sur SIGTERM.

### 2.2 Cycle de vie

```text
spawn
  │
  ├─ init config + logger
  ├─ open SQLite
  ├─ build CoreHost (globals)
  ├─ recover sessions (SessionRestart)
  ├─ ACP initialize handshake
  │
  ├─ boucle de requêtes ACP
  │    ├─ session/new → open Location
  │    ├─ session/prompt → run turn
  │    └─ session/cancel → interrupt
  │
  ├─ stdin EOF / SIGTERM / ACP shutdown
  ├─ interrupt active turns
  ├─ close Locations
  ├─ close SQLite
  └─ exit 0
```

### 2.3 Règles de sortie

- **stdout** : uniquement des messages JSON-RPC ACP, un par ligne, UTF-8.
- **stderr** : logs, erreurs de démarrage, traces.
- Un `console.log` accidentel est un bug bloquant.
- Le process ne doit jamais écrire de bannière, de progression ou de couleur sur stdout.
- Les erreurs non récupérables sont écrites sur stderr puis le process sort avec un code non nul.

### 2.4 Signaux

| Signal | Comportement |
| --- | --- |
| `SIGINT` | annule les turns actifs, ferme, exit 130 |
| `SIGTERM` | idem, exit 143 |
| `SIGHUP` | ignoré ou traité comme SIGTERM |
| stdin EOF | arrêt propre, exit 0 |
| `SIGKILL` | aucune action possible ; la reprise se fait au prochain démarrage |

## 3. Modules

### 3.1 `src/main.ts`

- vérifie que stdout est un pipe ;
- installe les handlers de signaux ;
- crée le logger stderr ;
- crée le `CoreHost` ;
- démarre `ACPConnection` ;
- ne contient aucune logique métier.

### 3.2 `src/acp/`

| Fichier | Rôle |
| --- | --- |
| `connection.ts` | transport NDJSON, ids, erreurs JSON-RPC |
| `agent.ts` | handlers ACP, enregistrement des méthodes |
| `service.ts` | initialize, sessions, modes, config options |
| `sessions.ts` | attachement session ↔ cwd ↔ MCP |
| `prompt.ts` | conversion des content blocks ACP |
| `turn.ts` | exécution d'un prompt, annulation, file d'attente |
| `translate.ts` | événements Core → `session/update` |
| `permission.ts` | `permission.asked` → `session/request_permission` |
| `content.ts` | texte, images, ressources, fichiers |
| `catalog.ts` | modèles, agents, commandes, skills |
| `config-option.ts` | modes et options de session |
| `replay.ts` | `session/load` (historique) |
| `error.ts` | erreurs ACP et mapping |
| `directories.ts` | `cwd` + `additionalDirectories` |

Le code ACP d'OpenCode (`packages/cli/src/acp/`) est une base réutilisable. Harsnake en reprend la structure et remplace le client HTTP par un **HarnessClient** en process.

### 3.3 `src/host/`

| Fichier | Rôle |
| --- | --- |
| `core-host.ts` | compilation des services globaux, ouverture/fermeture |
| `core-nodes.ts` | liste des nœuds Core utilisés |
| `replacements.ts` | stubs des services produit |
| `instances.ts` | cache Location → Instance |
| `lifecycle.ts` | arrêt ordonné |

### 3.4 `src/agent/`

| Fichier | Rôle |
| --- | --- |
| `runner.ts` | boucle turn/step (adaptée de Core) |
| `prompt.ts` | assemblage du prompt |
| `compaction.ts` | seuils, résumé |
| `tokens.ts` | ledger et budgets |
| `title.ts` | titre heuristique |
| `subagent.ts` | délégation |
| `cancel.ts` | annulation coopérative |

### 3.5 `src/tools/`

- `registry.ts` : registre des outils Harsnake ;
- `read.ts`, `write.ts`, `edit.ts`, `glob.ts`, `grep.ts`, `shell.ts` ;
- `task.ts`, `skill.ts`, `mcp.ts` (phase 2) ;
- `output.ts` : tool output store ;
- `permission.ts` : wrapper permission.

### 3.6 `src/providers/`

- `openai-compatible.ts` ;
- `profiles.ts` ;
- `stream.ts` ;
- `errors.ts` ;
- `tokenizer.ts`.

### 3.7 `src/store/`

- `database.ts` ;
- `migrations/` ;
- `sessions.ts`, `messages.ts`, `parts.ts`, `inbox.ts` ;
- `tool-output.ts` ;
- `events.ts`.

### 3.8 `src/mcp/`

- `connection.ts` ;
- `stdio.ts`, `http.ts` ;
- `lifecycle.ts` ;
- `disclosure.ts` ;
- `tools.ts`.

### 3.9 `src/config/`

- `schema.ts` ;
- `load.ts` ;
- `defaults.ts` ;
- `env.ts`.

### 3.10 `src/observability/`

- `logger.ts` ;
- `token-ledger.ts` ;
- `metrics.ts` ;
- `redact.ts`.

## 4. Règles de dépendance

```text
schema (Core)
  ▲
  ├── ai
  ├── core
  ├── store
  ├── tools
  ├── providers
  ├── mcp
  └── agent
        ▲
        ├── host
        └── acp
              ▲
            main
```

- `acp` ne dépend pas de `tools` directement : il passe par `agent`.
- `tools` ne dépend pas d'`acp`.
- `store` ne dépend pas d'`agent`.
- `providers` ne dépend pas de `core`.
- `main` est le seul à connaître `process.stdin/stdout`.
- Aucun module ne dépend de `server`, `protocol`, `client`, `sdk`, `app`, `tui`, `desktop`.

## 5. CoreHost

### 5.1 Rôle

`CoreHost` compile une fois les services **globaux** du Core et fournit :

```ts
interface CoreHost {
  readonly locations: LocationServiceMap.Interface
  readonly sessions: Session.Interface
  readonly events: Stream.Stream<Event.Payload>
  readonly open: (ref: Location.Ref) => Effect.Effect<Instance.Services>
  readonly close: Effect.Effect<void>
}
```

### 5.2 Composition

```ts
const coreNodes = [
  App.node,
  Global.node,
  FSUtil.node,
  Database.node,
  KV.node,
  Bus.node,
  Job.node,
  Project.node,
  Session.node,
  Instance.node,
  LocationServiceMap.node,
  LocationActivity.node,
  SessionRestart.node,
  SessionTransfer.node,
  InstructionEntry.node,
  PermissionSaved.node,
  BlobStore.node,
  EventLogger.node, // optionnel
]
```

`CoreHost` utilise `AppNodeBuilder.build(LayerNode.group(coreNodes), replacements)`.

### 5.3 Remplacements

| Nœud | Remplacement MVP | Raison |
| --- | --- | --- |
| `Database` | `Database.configured({ path })` | chemin contrôlé |
| `Bus` | `Bus.configured({ persist: true })` | replay |
| `App` | `App.configured({ version, channel: "local" })` | identité |
| `Config` | `Config.configured({ project: true, global: true })` | config locale |
| `ModelsDev` | `ModelsDev.configured({ fetch: false })` | pas de réseau au boot |
| `CodeModeApi` | service `unavailable` | pas de HTTP |
| `ServerHandoff` | no-op | pas de serveur |
| `PersistentPty` | stub `Unavailable` | pas de process-daemon |
| `Pty` | stub | terminal délégué à ACP |
| `Shell` | stub | outil `shell` Harsnake via ACP terminal |
| `Form` | stub `Unsupported` | questions hors MVP |
| `Image`, `Generate`, `Voice` | stubs | outils non enregistrés |
| `Artifact`, `Rpc`, `WebSearch`, `UsageLimits` | stubs | hors MVP |
| `WorktreeStrategies` | stub | Paseo gère les worktrees |
| `LocationWatcher` | désactivé | pas de watcher initial |
| `PluginSupervisor` | activé mais discovery externe off | built-ins/agents |

Le stub DOIT échouer avec une erreur typée si un chemin de code non supporté l'appelle, jamais retourner `undefined` silencieusement.

### 5.4 Instances

- Une Location = un `cwd` ACP canonique.
- `LocationServiceMap.get` compile l'Instance à la première session.
- L'Instance est fermée quand la dernière session active de ce `cwd` est fermée, ou au shutdown.
- Les sessions peuvent partager une Instance si elles ont le même `cwd`.
- Un `additionalDirectory` ACP est ajouté aux chemins autorisés, pas à la Location.

### 5.5 Boot paresseux

- Le process démarre sans ouvrir de Location.
- `session/new` ouvre la Location.
- `session/load` ouvre la Location de la session.
- Un `cwd` invalide → `InvalidRequest` ACP, pas un crash.

## 6. Flux d'un prompt

```text
ACP session/prompt
  │
  ├─ valider session + contenu
  ├─ Session.prompt({ text, files, delivery: "steer" })
  │    ├─ admission durable
  │    └─ wake
  ├─ souscrire aux événements de la session
  ├─ traduire en session/update
  ├─ attendre la fin du turn
  └─ répondre à session/prompt
```

Le stream ACP doit commencer avant la fin du turn. Un prompt long ne bloque pas la boucle ACP : le turn tourne dans un fiber supervisé.

## 7. Concurrence

- Une seule exécution par session (Core le garantit).
- Plusieurs sessions peuvent tourner en parallèle.
- Une seule boucle de lecture stdin.
- Les notifications ACP sont sérialisées par session pour préserver l'ordre.
- Les requêtes ACP peuvent être traitées en parallèle si elles concernent des sessions différentes.
- Un `session/cancel` ne bloque pas les autres sessions.

## 8. Arrêt

Ordre :

1. arrêter d'accepter de nouvelles requêtes ACP ;
2. annuler les turns actifs (`Session.interrupt`);
3. attendre les fibers avec un timeout (`ShutdownDeadline`, 5 s) ;
4. fermer les Locations ;
5. fermer le bus et la base ;
6. fermer le logger ;
7. exit.

Un turn interrompu par shutdown conserve son claim et sera repris.

## 9. Packaging

### 9.1 Binaire

- `harsnake` (Bun compile) ;
- sous-commande unique `acp` ;
- `harsnake --version` ;
- `harsnake acp --config <path>` ;
- pas d'autre commande au MVP.

### 9.2 Dépendances

- `effect` ;
- `@opencode/core` ;
- `@opencode/schema` ;
- `@opencode/ai` ;
- `@agentclientprotocol/sdk` ;
- `@effect/sql-sqlite-bun` (ou node) ;
- `drizzle-orm` ;
- `@parcel/watcher` (si watcher) ;
- `ripgrep` (binaire ou npm) ;
- pas de `solid-js`, `electron`, `@opentui/*`, `hono`, `vite`.

### 9.3 Taille cible

- < 80 Mo pour le binaire (hors modèle) ;
- < 150 Mo de RSS au repos ;
- démarrage < 300 ms.

## 10. Profils de Core

### Profil A — `core-full` (MVP)

- Core complet en dépendance.
- Fonctions produit désactivées par config/stubs.
- Aucun code Core supprimé.
- But : valider ACP et la boucle agent rapidement.

### Profil B — `core-lean` (v1)

- Modules Core supprimés du build :
  - `artifact`, `automation`, `push`, `machine`, `workspace`, `space`, `worktree`, `identity`, `env-secret`, `account`, `browser`, `plugin` externe, `persistent-pty`, `pty`, `lsp`.
- Nœuds du graphe retirés ou remplacés.
- But : réduire la surface, les dépendances et le temps de boot.

État implémenté : les nœuds `Artifact`, `Generate`, `Voice`, `UsageLimits`, `WebSearch`,
`Reference`, `Form`, `Rpc`, `WorktreeStrategies` et `McpTool` sont remplacés par des
layers sans dépendance dans chaque Location. Le patch `vendor/core-patch` ajoute
`childReplacements` à `buildLocationServiceMap`/`AppNodeBuilder` sans modifier le reste
de Core. Les modules npm correspondants restent présents dans `node_modules` ; leur
suppression du bundle nécessiterait un build Core complet.

### Profil C — `core-min` (v2)

- Seulement : session, runner, tool, permission, provider/model, config, mcp, snapshot.
- Store SQLite propre.
- But : harnais minimal, lisible, portable.

Le MVP DOIT être construit pour permettre B sans réécrire l'ACP.

## 11. Réutilisation du code OpenCode

| Élément | Réutilisation |
| --- | --- |
| `packages/cli/src/acp/*` | structure, traduction, permissions, sessions |
| `packages/core/src/session/*` | sessions, inbox, exécution |
| `packages/core/src/session/runner/*` | boucle step, retries, compaction |
| `packages/core/src/tool/*` | registre, exécution |
| `packages/core/src/permission/*` | policies, approbations |
| `packages/core/src/provider.ts`, `model.ts` | résolution |
| `packages/ai/*` | protocoles, streaming |
| `packages/schema/*` | contrats |
| `packages/core/src/database/*` | SQLite, migrations |

À ne pas réutiliser :

- `packages/server/*`, `packages/protocol/*`, `packages/client/*` ;
- `packages/app/*`, `packages/tui/*`, `packages/desktop/*` ;
- `packages/gui-plugins/*`, `packages/session-ui/*`, `packages/ui/*` ;
- `packages/cli-rs`, `packages/process-daemon`.

## 12. Critères d'acceptation

1. `harsnake acp` démarre sans ouvrir de port.
2. stdout ne contient que du JSON-RPC valide.
3. Un `session/new` ouvre une Location et crée une session.
4. Un `session/prompt` streame des `session/update`.
5. Un `session/cancel` interrompt le turn.
6. Un SIGTERM ferme proprement en < 5 s.
7. Aucun processus enfant orphelin après arrêt.
8. Le process ne dépend d'aucun package UI/serveur.
9. Le CoreHost peut être testé avec une base `:memory:`.
10. Le profil B peut être activé sans changer l'ACP.

# Schémas et identifiants

## 1. Rôle de `@opencode/schema`

`packages/schema` est la couche de contrats **pure** : aucune dépendance à un service runtime, aucun accès fichier ou réseau. Elle contient :

- les structures Effect Schema échangées entre Core, Protocol, Client et SDK ;
- les définitions d'événements (durables/éphémères) ;
- les schémas de configuration ;
- les identifiants brandés et leurs générateurs ;
- les payloads de session, messages, outils, permissions, providers, modèles, MCP, workspaces, etc.

Elle est publiée comme `@opencode/schema` et consommée partout.

## 2. Conventions Effect Schema

### Classes vs Structs

- Les objets « riches » qui portent des méthodes ou servent de types nominaux utilisent `Schema.Class` (ex. `Config.Info`, `Mcp.TimeoutConfig`).
- Les payloads simples utilisent `Schema.Struct` avec `annotate({ identifier: "..." })` pour produire un nom stable dans OpenAPI et les erreurs.
- Les unions typées utilisent `Schema.toTaggedUnion("type")` (ex. `SessionMessage.Info`, `Permission.Rule`).

### Champs optionnels

Le helper `optional(schema)` (`packages/schema/src/schema.ts`) combine `Schema.optionalKey` et une transformation de décodage qui accepte `undefined` de façon permissive. Il est préféré à `Schema.optional` brut pour les payloads JSON où un champ peut être absent ou `null`.

### Chemins

```ts
RelativePath = Schema.String.pipe(Schema.brand("RelativePath"))
AbsolutePath = Schema.String.pipe(Schema.brand("AbsolutePath"))
```

Ces brands empêchent de passer un chemin relatif là où un absolu est attendu. Les conversions se font aux frontières (Location, FileSystem, Project).

### Dates et nombres

- `DateTimeUtcFromMillis` décode un timestamp millisecondes en `DateTime.Utc` et l'encode en nombre.
- `PositiveInt`, `NonNegativeInt` bornent les entiers.
- `Money.USD` est un `number` fini représentant des dollars.

### Identifiants

`packages/schema/src/identifier.ts` génère des identifiants **triables par temps** :

- 6 octets de timestamp (48 bits) + compteur 12 bits, encodés en hexadécimal ;
- 14 caractères aléatoires (base62) pour l'unicité ;
- `ascending()` pour les événements (ordre croissant), `descending()` pour les sessions (les plus récentes d'abord).

Format : 26 caractères. Les IDs sont brandés et préfixés :

| Type | Préfixe | Générateur |
| --- | --- | --- |
| Session | `ses_` | `SessionID.create()` (descending) |
| Message | `msg_` | `SessionMessage.ID.create()` |
| Événement | `evt_` | `Event.ID.create()` (ascending) |
| Permission | `per_` | `Permission.ID.create()` |
| Artefact | `art_` | `Artifact.ID.create()` |
| Automatisation | `aut_` | `Automation.ID.create()` |
| Secret d'environnement | `sec_` | `EnvSecret.ID.create()` |
| Blob | `blob_` | `BlobStore.ID.create()` |
| Workspace | `wrk_` | `WorkspaceID` |
| Credential | `cred_` | `Credential.ID.create()` |

Les IDs de tool call (`CallID`) et de snapshot sont brandés mais générés par les couches qui les possèdent.

## 3. Modules de contrats

| Module | Contenu |
| --- | --- |
| `agent.ts` | `Agent.ID`, `Agent.Info` (nom, description, mode, modèle, prompt, tools, permissions) |
| `artifact.ts` | `Artifact.ID`, métadonnées, provider, audiences |
| `automation.ts` | `Automation.ID`, schedule, payload, statut |
| `command.ts` | `Command.Info` (nom, description, template, agent, modèle) |
| `config.ts` + `config/*` | `Config.Info` et sous-schémas (agents, commands, MCP, providers, policies, flags…) |
| `connection.ts` | Statut de connexion d'intégration |
| `credential.ts` | OAuth/clé/externe, événements de credential |
| `environment.ts` | `Environment.ID`, placeholders (`local:`, `machine:`) |
| `env-secret.ts` | Secrets d'environnement et leur cycle de vie |
| `event.ts` | Définition d'événement, enveloppe, payload, séquence, version |
| `event-log.ts` | Marqueur `log.synced` |
| `file-diff.ts` | `FileDiff.Info` (avant/après, hunks, statut) |
| `filesystem.ts` | Événements de fichiers, entrées, glob |
| `form.ts` | Formulaires structurés (questions) |
| `generate.ts` | Génération texte/image/vidéo, fichiers produits |
| `goal.ts` | Statut d'objectif |
| `instruction.ts` / `instruction-entry.ts` | Instructions et leur découverte |
| `integration.ts` / `integration-id.ts` | Intégrations (providers, MCP, console) |
| `job.ts` | `Job.Kind` (`shell`, `subagent`, `image`, `video`, `codemode`) et état |
| `llm.ts` | `FinishReason`, types de messages LLM |
| `location.ts` | `Location.Ref`, `Info`, `PublicRef` |
| `machine.ts` | Machines distantes, lien, identité |
| `mcp.ts` | Config locale/distante, OAuth, timeouts, protocole |
| `model.ts` | `Model.ID`, `Info`, `Ref`, capabilities, coûts, variantes |
| `model-compatibility.ts` | Champs de raisonnement par provider |
| `models-dev.ts` | Catalogue models.dev |
| `money.ts` | `Money.USD` |
| `permission.ts` | `Permission.Rule`, `Ruleset`, `Request`, `Reply`, `Effect` |
| `permission-saved.ts` | Permissions persistées (`always`) |
| `persistent-pty.ts` | PTY persistants |
| `plugin.ts` | `Plugin.ID`, hooks, contributions |
| `project.ts` / `project-id.ts` | Projet, VCS, icône |
| `prompt.ts` / `prompt-input.ts` | Prompt, attachments, mentions, fichiers, médias |
| `provider.ts` | Provider, settings, transport, cache, compaction |
| `pty.ts` / `pty-ticket.ts` | PTY et tickets de connexion |
| `push.ts` | Notifications push, devices |
| `question.ts` | Questions interactives |
| `reference.ts` | Références locales/Git |
| `rpc.ts` | RPC typé entre hôte et plugins |
| `session.ts` / `session-*.ts` | Session, messages, inbox, erreurs, stats, transfert, revert, fork, metadata |
| `shell.ts` | Shells disponibles et options |
| `skill.ts` | Skills |
| `snapshot.ts` | Snapshots de fichiers |
| `space.ts` | Espaces |
| `token-usage.ts` | Tokens et coûts |
| `tool.ts` | Outil, contenu, résultat, métadonnées, freeform |
| `tui-event.ts` | Événements TUI (`tui.prompt.append`) |
| `usage-limits.ts` | Limites d'usage |
| `vcs.ts` / `vcs-event.ts` | Git/VCS |
| `websearch.ts` | Recherche web |
| `workspace.ts` / `workspace-event.ts` | Workspaces |
| `worktree.ts` / `worktree-event.ts` | Worktrees |

## 4. Le modèle Session

### Session.Info

Une session contient notamment :

- `id`, `slug`, `version`, `projectID`, `parentID?` ;
- `location` (`directory`, `workspaceID?`), `subpath` ;
- `title`, `agent?`, `model?` ;
- `metadata`, `permissions` ;
- `time` (`created`, `updated`, `archived?`, `idle?`, `viewed?`) ;
- `revert?`, `usage`, `stats`.

### SessionMessage.Info

Union typée par `type` :

| Type | Rôle |
| --- | --- |
| `user` | Message utilisateur (texte, fichiers, agents, skills, metadata) |
| `synthetic` | Message injecté par le système (notification de shell, résultat de sous-agent, etc.) |
| `assistant` | Réponse modèle : contenu (`text`, `reasoning`, `tool`), modèle, agent, usage, retry |
| `system` | Message système |
| `skill` | Activation d'une skill |
| `shell` | Commande shell et son résultat |
| `compaction` | Marqueur de compaction (`running`, `completed`, `failed`) |
| `idle` | Marqueur de fin de travail |
| `agent-switched` / `model-switched` / `location-switched` | Changements de contexte |

### Parties

`session_part` stocke les parties d'un message : texte, raisonnement, outil (streaming/running/completed/error), fichier, snapshot, patch, etc. Les parties sont projetées depuis les événements de stream.

## 5. Le modèle Tool

`Tool.Info` déclare :

```ts
{
  name: string
  description: string
  input: Schema
  output?: Schema
  execute: (input, context) => Effect<Result>
  metadata?: ...
  durable?: ...
  idempotent?: ...
  freeform?: ...
}
```

- `input`/`output` sont des schémas Effect (ou Standard Schema) ;
- `execute` reçoit un `Tool.Context` avec `sessionID`, `agent`, `messageID`, `CallID`, `progress`, `cancel`, `tool` (appels imbriqués) ;
- `Result` contient du contenu modèle (`text`, `file`, `image`) et des métadonnées ;
- `durable` décrit les phases durables d'un outil long (Code Mode, shell) ;
- `idempotent` permet de rejouer un appel sans double effet ;
- `freeform` permet à un modèle de fournir un texte brut ou un JSON, avec un champ requis.

## 6. Le modèle Permission

```ts
Permission.Rule = { action, resource, effect: "allow" | "deny" }
Permission.Ruleset = Rule[]
Permission.Request = { id, sessionID, agent, action, resources, ... }
Permission.Reply = "once" | "always" | "reject"
```

Les actions incluent `read`, `edit`, `external_directory`, `shell`, `task`, `webfetch`, `websearch`, `artifact_publish`, `mcp`, `skill`, `question`, etc. Les ressources sont des chemins, motifs glob, noms d'outils ou URLs selon l'action.

## 7. Versionnement et compatibilité

- Chaque événement durable porte une `version` ; `SessionLegacy.event(type, data)` met à niveau les anciennes formes au décodage.
- Les schémas de config acceptent les champs inconnus (`onExcessProperty: "ignore"`) pour rester tolérants.
- Les endpoints expérimentaux sont isolés sous `/api/experimental/*` et peuvent changer sans alias.
- Les mouvements d'API publiées conservent des alias `@deprecated` jusqu'à la mineure suivante.

## 8. Bonnes pratiques

1. **Valider à la frontière** : décoder une fois (HTTP, config, fichier), puis passer des types sûrs.
2. **Ne pas réutiliser un schéma pour deux intentions** : un payload d'événement n'est pas un payload HTTP.
3. **Préférer `Schema.Class`** quand un type doit être nominal ou porter des méthodes.
4. **Annoter les identifiants** : les noms stables apparaissent dans OpenAPI et les messages d'erreur.
5. **Ne pas mettre de logique dans Schema** : les helpers de calcul vont dans Core.

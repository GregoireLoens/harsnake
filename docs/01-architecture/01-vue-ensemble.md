# Vue d'ensemble de l'architecture

## 1. Les surfaces produit

OpenCode se présente sous plusieurs formes qui partagent le même runtime :

| Surface | Package | Nature |
| --- | --- | --- |
| CLI/TUI | `packages/cli`, `packages/tui` | Terminal interactif, commandes headless, gestion du service local |
| CLI Rust | `packages/cli-rs` | Réimplémentation performante du client (TUI, ACP, drive) en Rust |
| Application web | `packages/app` | SPA SolidJS/Vite, utilisable dans un navigateur |
| Application desktop | `packages/desktop` | Coquille Electron autour de l'app web |
| SDK TypeScript | `packages/sdk`, `packages/client` | Accès typé au serveur, généré depuis Protocol |
| ACP | `packages/cli/src/acp`, `packages/cli-rs/crates/acp` | Adaptation pour éditeurs (Agent Client Protocol) |
| Plugins GUI | `packages/gui-plugins` | Extensions de l'interface web/desktop |

Toutes parlent au **même serveur local** via HTTP et SSE (plus WebSocket pour certains canaux comme les terminaux et le push).

## 2. Topologie d'exécution

```text
┌────────────────────────────── machine de l'utilisateur ──────────────────────────────┐
│                                                                                       │
│  CLI / TUI / Desktop / Web                                                             │
│        │                                                                              │
│        │  HTTP + SSE (localhost, mot de passe local)                                   │
│        ▼                                                                              │
│  ┌─────────────────────────────┐        ┌──────────────────────────────┐               │
│  │  opencode server            │        │  process-daemon (Rust)        │               │
│  │  Effect HttpApi             │◄──────►│  processus persistants, PTY   │               │
│  │  Core runtime               │        └──────────────────────────────┘               │
│  │  SQLite (WAL) + fichiers    │                                                        │
│  └─────────────────────────────┘                                                        │
│        │                                                                              │
│        ▼                                                                              │
│  providers LLM (HTTPS) · MCP servers · shells · Git · PTY                              │
└───────────────────────────────────────────────────────────────────────────────────────┘
```

Le serveur peut être :

- **éphémère**, lancé par la CLI pour une commande ;
- **managé**, démarré en arrière-plan et réutilisé par plusieurs clients (service local) ;
- **explicite**, pointé par `--server` vers une URL et un mot de passe.

## 3. Les couches

### 3.1 Schema (`packages/schema`)

Contrats purs, sans logique runtime : structures Effect Schema, identifiants brandés, définitions d'événements, configuration, messages, outils, permissions. C'est la couche dont dépendent toutes les autres.

### 3.2 AI (`packages/ai`)

API unifiée pour les modèles : `ai.generate`, `ai.stream`, `ai.loop`, images, vidéos, voix, embeddings. Deux surfaces : Promise (`@opencode/ai`) et Effect (`@opencode/ai/effect`). Les providers sont des adaptateurs de protocole.

### 3.3 Core (`packages/core`)

Le runtime local, découpé en services Effect :

- **Location/Instance** : graphe de services par répertoire ;
- **Session** : admission, exécution, événements durables, projections ;
- **Runner** : steps LLM, outils, permissions, compaction, retries ;
- **Tool** : registre, exécution, Code Mode ;
- **Provider/Model/Agent/Command/Skill** : configuration et résolution ;
- **MCP/Plugin** : extensibilité ;
- **Filesystem/Snapshot/VCS/Worktree/Pty/Shell** : accès machine ;
- **Job/Automation/Artifact/Blob/Identity/Credential** : services périphériques.

### 3.4 Protocol (`packages/protocol`)

Définition déclarative de l'API HTTP avec Effect `HttpApi` : 44 fichiers de groupes (33 groupes composés), chemins, payloads, erreurs, middlewares. C'est la source de vérité pour le serveur et pour le SDK généré.

### 3.5 Server (`packages/server`)

Assemble le graphe Core, monte les routes Protocol, applique l'authentification, le middleware de Location/Session, les erreurs, et expose SSE/WebSocket. Il ne contient presque pas de logique métier : les handlers délèguent aux services Core.

### 3.6 Client (`packages/client`)

Client HTTP/SSE généré et runtime : transports, reconnexion, types, erreurs, helpers de service. Il ne dépend jamais de Core ni de Server.

### 3.7 SDK (`packages/sdk`)

Composition pratique : client + helpers + accès aux types Core/Server pour les intégrateurs. C'est la surface publiée.

## 4. Le modèle Location → Instance → Session

### Location

Une Location est un couple :

- `directory` : chemin absolu ;
- `workspaceID` optionnel : placement explicite (workspace managé).

Elle est normalisée par `LocationServiceMap.canonical`. Un même répertoire physique peut être référencé par plusieurs chemins (symlinks, casing) ; la canonicalisation évite de compiler deux instances pour rien.

### Instance

Une Instance est **un graphe de services compilé pour une Location**. Le graphe est déclaré dans `packages/core/src/instance.ts` : une soixantaine de nœuds, du plus fondamental (App, Location, Config, Database) au plus haut (SessionRunner, Tool, Snapshot). Les services globaux (bus, base, hôte d'environnement) sont construits une fois et partagés par un `LayerNode.Host`.

Les instances sont mises en cache dans `LocationServiceMap` (un `LayerMap` avec TTL infini tant que l'instance est saine). Une instance peut être invalidée (config supprimée, workspace déplacé, échec de boot), ce qui ferme son scope et permet une reconstruction.

### Session

Une Session est rattachée à une Location (`session.location`). `Instance.provide(session)` sélectionne l'instance à utiliser pour toutes les opérations de cette session. C'est ce qui garantit qu'un outil, un provider ou une permission lit la configuration **de la session**, pas celle du processus appelant.

## 5. Le flux d'une requête

Prenons un prompt utilisateur envoyé par la TUI :

1. **Transport** : `POST /api/session/:sessionID/prompt` (ou l'endpoint de message selon la version du client).
2. **Middleware** : `Authorization` vérifie le mot de passe local ; `LocationMiddleware` résout la Location ; `SessionLocationMiddleware` vérifie que la session appartient bien à cette Location.
3. **Handler serveur** : appelle `Session.prompt`.
4. **Admission** : `SessionInbox.admit` écrit `session.inbox.enqueued` dans le bus durable ; la projection insère une ligne `session_inbox` et le message devient visible dans l'inbox.
5. **Réveil** : `SessionExecution.wake` réveille le coordinateur de la session.
6. **Drain** : le runner charge l'historique, promeut l'item d'inbox (événement `session.inbox.delivered`), prépare le contexte (instructions, skills, références), résout le modèle et l'agent.
7. **Step** : `llm.stream` est appelé ; les événements de stream (texte, raisonnement, tool input) sont publiés sur le bus, certains durablement.
8. **Outils** : si le modèle demande un outil, le runner vérifie les permissions, exécute l'outil, publie le résultat, puis **rappelle le modèle** pour un nouveau step.
9. **Fin** : le step terminal publie `session.execution.succeeded` (ou `failed`/`interrupted`) et le claim est libéré.
10. **Clients** : les événements sont poussés en SSE ; les clients appliquent les projections ou rechargent les messages.

Les détails sont dans `07-flux/session-bout-en-bout.md`.

## 6. Le stockage

OpenCode utilise SQLite (via Drizzle + Effect SQL) avec :

- un **journal d'événements** (`event`, `event_sequence`) ;
- des **projections** : `session`, `session_message`, `session_part`, `session_inbox`, `permission`, `job`, `workspace`, `project`, etc. ;
- des tables de support : `account`, `credential`, `env_secret`, `artifact`, `blob`, `automation`, `machine`, `kv`.

Le schéma est versionné par 76 migrations dans `packages/core/src/database/migration/`. La base est en WAL et vit dans le répertoire de données global (`~/.local/share/opencode` selon la plateforme), pas dans le projet.

## 7. Les invariants à respecter

Ces règles sont explicitement documentées dans `AGENTS.md` et les specs :

1. **Durabilité minimale** : un événement durable ne contient qu'un fait irréductible ; le reste est dérivé par projection.
2. **Admission séparée de l'exécution** : `Session.prompt` admet et réveille, il n'exécute pas le modèle.
3. **Un step = un `llm.stream`** : pas de boucle d'outils en mémoire. Chaque step repart de l'historique rechargé.
4. **Exécution process-local** : `SessionExecution` raisonne par Session ID, jamais par layer. Le clustering n'est pas implémenté.
5. **Claim write-ahead** : démarrer une exécution écrit l'intention ; un claim sans terminal est repris au démarrage.
6. **Location-scoped** : runner, outils, permissions, fichiers et providers sont liés à la Location.
7. **Plugins asynchrones** : le serveur ne bloque jamais sur le chargement des plugins ; les clients attendent côté client.
8. **Pas de dépendance inverse** : Client ne dépend pas de Core/Server ; Schema ne dépend de rien de runtime.

## 8. Ce qui n'est pas dans ce dépôt

- Le service cloud de partage de sessions (retiré en V1, voir `services/legacy`).
- Le backend de l'application data (`packages/data`, `services/data`) : site de statistiques.
- Le site marketing (`services/site`) et le serveur de mises à jour (`services/update`) : périphérie de distribution.
- Le clustering multi-serveurs : les commentaires du code le réservent comme évolution future ; le claim n'est pas un fencing distributed lock.

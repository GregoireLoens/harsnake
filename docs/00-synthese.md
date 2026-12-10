# Synthèse exécutive

## Qu'est-ce qu'OpenCode ?

OpenCode est un **agent de codage IA local-first**, distribué sous plusieurs formes : CLI interactive (TUI), commandes headless, application web, application desktop, SDK TypeScript, intégration ACP pour éditeurs. Le produit expose un **serveur local** qui détient l'état (sessions, messages, configuration, permissions) et des **clients** qui s'y connectent en HTTP + SSE.

Le dépôt analysé est un monorepo Bun/TypeScript de grande taille, complété par un client Rust (`packages/cli-rs`, 769 fichiers Rust) et plusieurs applications SolidJS.

## Chiffres clés (version 2.5.1)

| Mesure | Valeur |
| --- | --- |
| Fichiers TypeScript/TSX | **8 379** |
| Lignes TypeScript/TSX | **≈ 1,68 million** |
| Fichiers Rust | **769** |
| Manifestes de workspace | **42** : 30 packages, 4 plugins, 5 services, 3 packages `data` |
| Groupes d'API Protocol | **44** fichiers de groupes, **33** groupes montés |
| Migrations SQLite | **76** |
| Specs d'architecture V2 | **8** documents, ≈ 1 900 lignes |
| Plus gros packages | `app` (405 k lignes), `cli-rs` (368 k), `core` (314 k), `gui-plugins` (157 k), `tui` (130 k) |

## La thèse d'architecture

OpenCode V2 repose sur cinq idées structurantes.

### 1. Un graphe de services par répertoire de travail

Tout part d'une **Location** : un chemin absolu, éventuellement associé à un workspace. Pour chaque Location, le runtime compile une **Instance** : un graphe de services Effect (config, providers, modèles, outils, permissions, MCP, plugins, fichiers, snapshots, terminaux…). Les instances sont mises en cache par `LocationServiceMap`, avec des services globaux partagés (base de données, bus, hôtes d'environnement).

Conséquence : deux projets ouverts dans le même serveur ont chacun leur configuration, leurs plugins, leurs outils et leurs modèles, sans redémarrage.

### 2. Une session durable, journalisée et réconciliable

Une **Session** n'est pas un tableau de messages en mémoire. C'est un **agrégat durable** :

- les prompts sont d'abord *admis* dans une boîte de réception durable (`session_inbox`) via `session.inbox.enqueued` ;
- un coordinateur process-local (`SessionRunCoordinator`) réveille l'exécution ;
- chaque **Step** est un appel `llm.stream` explicite, qui repart de l'historique rechargé ;
- les événements durables sont écrits dans SQLite et projetés dans les tables de lecture ;
- un **claim write-ahead** marque une exécution en cours ; s'il survit à un crash, le serveur reprend la session au démarrage ;
- les clients peuvent rejouer le journal (`/api/event`, `/api/session/:id/log`) avec un curseur et un marqueur `Synced`.

Cette conception permet la reconnexion, la reprise après crash, l'audit et plusieurs clients simultanés.

### 3. L'IA est une couche indépendante, schema-first

`packages/ai` fournit une API unifiée (text, image, vidéo, voix, transcription, décisions, embeddings) au-dessus de multiples protocoles : OpenAI Chat Completions, OpenAI Responses, Anthropic Messages, Gemini, Bedrock Converse, et tout endpoint compatible OpenAI. Le cœur ne connaît pas les particularités de chaque fournisseur : il manipule des messages, des outils, des événements de stream et des erreurs normalisées.

### 4. Les outils sont des plugins de première classe

Le registre d'outils (`packages/core/src/tool.ts`) est Location-scoped. Les outils intégrés (read, write, edit, glob, grep, shell, patch, todo, question, skill, subagent, webfetch, websearch, image/video, artifacts, automation, MCP, etc.) sont enregistrés par des **plugins internes**, exactement comme les outils externes. Chaque outil déclare un schéma d'entrée, un schéma de sortie, une exécution, des métadonnées de rendu et, éventuellement, une phase durable/idempotente.

**Code Mode** pousse la logique plus loin : au lieu d'appeler les outils un par un, le modèle écrit un programme TypeScript confiné qui appelle les outils comme des fonctions, avec permissions, limites et snapshots.

### 5. Tout est extensible, mais les frontières sont strictes

- **Plugins** : hooks sur le cycle de vie, configuration, providers, outils, sessions, HTTP, UI.
- **MCP** : serveurs locaux (stdio) et distants (HTTP/SSE), outils, ressources, prompts, événements, OAuth.
- **Skills** : capacités chargées à la demande depuis des fichiers `SKILL.md`.
- **Agents et commandes** : définition par configuration ou Markdown.
- **GUI plugins** : contributions d'écrans, panneaux, commandes, thèmes dans l'app web/desktop.
- **ACP** : adaptation pour les éditeurs (Zed, etc.).

Les dépendances sont orientées : `schema` ← `core`/`protocol` ← `server` ; `client` ne dépend jamais de `core` ni de `server` ; `sdk` compose l'ensemble.

## Carte mentale du système

```text
                         ┌──────────────────────────────┐
                         │        Clients               │
                         │ CLI/TUI · Web · Desktop      │
                         │ SDK · ACP · CLI Rust         │
                         └──────────────┬───────────────┘
                                        │ HTTP + SSE/WS
                         ┌──────────────▼───────────────┐
                         │        Server (Effect)       │
                         │ routes · auth · événements   │
                         └──────────────┬───────────────┘
                                        │ services
                         ┌──────────────▼───────────────┐
                         │         Core runtime         │
                         │ Session · Runner · Tools     │
                         │ Permission · Provider · MCP  │
                         │ Plugin · Code Mode · FS      │
                         └───────┬──────────────┬───────┘
                                 │              │
                    ┌────────────▼───┐   ┌──────▼──────────┐
                    │  AI (providers)│   │ SQLite + disque  │
                    │  stream/tools  │   │ événements, blobs│
                    └────────────────┘   └─────────────────┘
```

## Les grandes fonctionnalités couvertes

| Domaine | Ce que fait OpenCode |
| --- | --- |
| **Sessions** | Création, fork, archivage, renommage, déplacement, revert, compaction, export du log, reprise après crash |
| **Prompts** | Admission durable, delivery `steer`/`queue`, pièces jointes, agents, skills, commandes slash, mode « synthetic » |
| **LLM** | Multi-providers, variantes de modèles, raisonnement, cache, retries, timeouts, limitation de débit, usage/coûts |
| **Outils** | 30+ outils intégrés, outils MCP, outils de plugin, Code Mode, sorties tronquées, permissions par outil |
| **Permissions** | Rulesets ordonnés, politiques d'organisation, permissions sauvegardées, demandes interactives, questions |
| **Contexte** | Instructions (AGENTS.md, etc.), skills, références, recherche de sessions, compaction automatique/manuelle |
| **Fichiers** | Lecture/écriture/édition, glob/grep, watchers, snapshots, diffs, Git/worktrees, formatters (config LSP présente, runtime non implémenté dans Core) |
| **Extensibilité** | Plugins, MCP, skills, agents, commandes, providers dynamiques, GUI plugins |
| **Exécution** | Terminaux PTY, shell, jobs en arrière-plan, automatisations cron/push, sous-agents |
| **Artefacts** | Publication d'artefacts (Cloudflare, S3, Vercel), blobs, médias |
| **Identité** | Comptes, organisations, credentials, secrets d'environnement, OIDC |
| **Clients** | TUI riche, app web, desktop Electron, SDK typé, ACP, CLI Rust |

## Ce qui distingue cette implémentation

1. **Event sourcing pragmatique** : les événements durables sont minimaux (faits irréductibles) ; les projections reconstruisent l'état. Le journal est aussi l'API de streaming des clients.
2. **Effect partout** : services, couches, erreurs typées, scopes, fibers. Le graphe d'instances est compilé et mémoïsé, pas assemblé à la main.
3. **Séparation admission/exécution** : un prompt peut être accepté, durable et visible avant qu'un modèle soit appelé ; l'inverse est vrai aussi (reprise d'un step interrompu).
4. **Code Mode** : les outils deviennent une API programmable, avec un vrai runtime confiné, des permissions et des snapshots.
5. **Local-first multi-client** : le serveur local est la source de vérité ; les clients sont remplaçables, y compris un client Rust pour les performances.

## Guide de lecture

- Pour comprendre **comment une requête devient une réponse** : `07-flux/01-session-bout-en-bout.md` puis `03-core/02-execution-runner.md`.
- Pour **ajouter un outil** : `03-core/04-outils.md` puis `06-extensibilite/01-sdk-plugin.md`.
- Pour **brancher un provider** : `03-core/06-providers-modeles-ai.md` et `02-contrats/04-configuration.md`.
- Pour **intégrer un client** : `04-server/01-architecture-serveur.md`, `05-clients/sdk-et-acp.md` et `09-annexes/endpoints.md`.
- Pour **comprendre l'UI** : `05-clients/tui.md`, `05-clients/app-web.md`, `05-clients/desktop.md`.

## Limites de l'analyse

- Le corpus décrit le code, pas les intentions produit non écrites. Les choix futurs (clustering, partage de sessions) sont signalés comme tels.
- Certaines zones sont expérimentales et changent sans compatibilité : elles sont marquées.
- Les services hébergés (`services/*`) et les sites ne font pas partie du runtime local ; ils sont documentés comme périphérie.

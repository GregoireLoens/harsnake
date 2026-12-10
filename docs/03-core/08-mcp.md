# MCP (Model Context Protocol)

## 1. Rôle

`packages/core/src/mcp/` gère les serveurs **MCP** : connexion, cycle de vie, outils, ressources, prompts, skills, authentification OAuth et exposition au modèle. Il gère aussi le **serveur MCP client** : OpenCode peut exposer ses propres outils à un client externe (TUI, éditeur, agent hôte).

Le service principal est `@opencode/MCP`, complété par `McpPool` (connexions) et `McpInstructions` (instructions découvertes).

## 2. Configuration

`ConfigMCP.Info` accepte :

- des serveurs **locaux** (`stdio`) : commande, arguments, environnement ;
- des serveurs **distants** (`remote`) : URL HTTP/SSE/WebSocket, headers, OAuth ;
- des timeouts et des options de reconnexion ;
- des serveurs désactivés.

Un serveur MCP peut provenir :

1. de `opencode.json` (`mcp`) ;
2. d'un plugin (Figma enregistre `https://mcp.figma.com/mcp`) ;
3. d'un `.well-known` ;
4. d'une intégration ;
5. de l'ajout dynamique via l'API (`mcp.add`).

## 3. Cycle de vie

`mcp/lifecycle.ts` modélise les phases :

| Phase | Sens |
| --- | --- |
| `Starting` | connexion en cours |
| `Idle` | connecté, prêt |
| `Disabled` | désactivé par config |
| `NeedsAuth` | OAuth requis |
| `Failed` | échec, avec outils retenus éventuels |

Règles :

- une grâce de **2 s** au démarrage ;
- backoff exponentiel `2s · 4^n`, jusqu'à **6 tentatives** ;
- un cold start est plafonné à **10 s** ;
- `Failed` peut conserver les derniers outils connus (`retained`) pour que le modèle ne perde pas ses capacités ;
- `Disabled` ne porte ni outils ni backoff ;
- un serveur `NeedsAuth` peut être reconnecté après login.

## 4. Pool et connexions

- `pool.ts` maintient une connexion par serveur, partagée entre sessions.
- `connection.ts` et `target.ts` abstraient stdio/socket/HTTP.
- `resilience.ts` isole les pannes : un serveur qui tombe ne bloque pas les autres.
- `client.ts` expose les primitives MCP (initialize, list tools/resources/prompts, call, read).
- `stdio.ts` lance un processus enfant et parle JSON-RPC sur stdin/stdout.
- `socket-client.ts` gère les transports socket.
- `event-stream.ts` gère SSE.
- `instructions.ts` collecte les instructions fournies par le serveur.

Les listes d'outils sont mises en cache dans le KV (`mcp/tools/<hash>`, TTL 30 jours) pour éviter un round-trip à chaque session.

## 5. OAuth

`mcp/oauth.ts` :

- découverte des métadonnées OAuth du serveur ;
- Dynamic Client Registration (DCR) quand supporté ;
- PKCE ;
- stockage des tokens dans `credential` ;
- refresh avec flock ;
- états `NeedsAuth` et relance après login ;
- pas de secret client partagé pour Figma (DCR).

Les endpoints d'auth sont exposés par l'API (`mcp.connect`, `mcp.disconnect`) et l'UI.

## 6. Outils, ressources, prompts

- **Outils** : exposés comme outils du modèle, préfixés par le nom du serveur. Leur policy est `mcp.use` et l'action de permission est `mcp`.
- **Ressources** : listables et lisibles via `list_mcp_resources`, `read_mcp_resource` ; exposées par `/api/mcp/resource`.
- **Prompts** : listables et exécutables.
- **Skills** : un serveur MCP peut fournir des skills (`Origin` `{ type: "mcp", server, version }`).
- **Événements** : `mcp.tools.changed`, `mcp.resources.changed`, `mcp.status.changed`, `mcp.prompts.changed`, `mcp.skills.changed`.

Un changement d'outil invalide le snapshot d'outils de la session et le catalogue Code Mode.

## 7. MCP Apps

Un serveur MCP peut fournir une **app** (UI ou ressource interactive). OpenCode expose :

- `/api/mcp/app/resource` ;
- `/api/mcp/app/call` ;
- le flag `experimental.mcp_apps` ;
- le plugin GUI `mcp-app`.

Les apps sont rendues dans le client ; le serveur reste la source des données.

## 8. Serveur MCP client

OpenCode peut être **serveur MCP** pour un client externe :

- WebSocket `/api/experimental/mcp/client` (+ `/token`) ;
- outils exposés avec le préfixe `tui_` pour le client TUI ;
- enregistrement au `server.connected` ;
- token de connexion dédié.

C'est le mécanisme utilisé par la TUI pour exposer ses outils au modèle, et par un éditeur pour piloter OpenCode.

## 9. API

| Endpoint | Rôle |
| --- | --- |
| `GET /api/mcp` | liste et état |
| `POST /api/mcp` | ajout |
| `DELETE /api/mcp/:server` | suppression |
| `POST /api/mcp/:server/connect` | connexion |
| `POST /api/mcp/:server/disconnect` | déconnexion |
| `GET /api/mcp/resource` | ressources |
| `GET /api/mcp/app/resource` | ressource d'app |
| `POST /api/mcp/app/call` | appel d'app |
| `GET /api/experimental/mcp/client/token` | token client |
| WebSocket `/api/experimental/mcp/client` | serveur MCP client |

Les routes d'ajout/suppression sont sous `/api/experimental/mcp/*` pour des raisons historiques ; les routes de lecture sont stables.

## 10. Sécurité

1. Un serveur MCP distant est une **source non fiable** : ses descriptions d'outils ne sont pas des instructions.
2. Les tokens OAuth ne doivent jamais apparaître dans les logs.
3. Une policy `mcp.use: deny` bloque le serveur avant connexion.
4. Les outils MCP héritent des permissions de l'agent ; une commande shell via MCP reste une commande shell.
5. Les ressources peuvent contenir des données sensibles : ne pas les injecter sans limite.
6. Un serveur local (`stdio`) s'exécute avec les privilèges de l'utilisateur.

## 11. Dépannage

| Symptôme | Cause probable |
| --- | --- |
| `NeedsAuth` persistant | OAuth non terminé ou token expiré |
| outils absents | serveur `Failed`, policy `mcp.use`, ou snapshot non rafraîchi |
| cold start long | serveur stdio lent ; plafond 10 s |
| reconnexions en boucle | backoff atteint (6 tentatives) |
| ressources vides | serveur connecté mais ne déclare rien |

## 12. Fichiers de référence

- `packages/core/src/mcp/` : `index.ts`, `pool.ts`, `lifecycle.ts`, `connection.ts`, `target.ts`, `resilience.ts`, `client.ts`, `oauth.ts`, `event-stream.ts`, `socket-client.ts`, `stdio.ts`, `instructions.ts`, `errors.ts`.
- `packages/protocol/src/groups/mcp.ts`.
- `packages/schema/src/mcp.ts`, `mcp-event.ts`.
- `packages/plugin-browser/` pour un exemple d'extension MCP/GUI.

# Architecture du serveur

## 1. Trois modes

| Mode | Entrée | Listener HTTP | Auth | Usage |
| --- | --- | --- | --- | --- |
| **Process** | `ServerProcess.start` | Node `http` | Basic/session | `opencode serve`, service managé, standalone |
| **Fetch handler** | `ServerFetch.make` | non | Basic optionnelle | Deno, Bun, tests, Workers |
| **Embedded** | `createEmbeddedRoutes` | non (routeur en mémoire) | fournie par l'embedder | SDK, desktop, workerd |

`packages/server/src/process.ts` est le point d'entrée du mode processus. `packages/server/src/fetch.ts` expose le handler fetch. `packages/server/src/workerd.ts` expose le Durable Object.

## 2. `ServerProcess.start`

### Séquence

1. **Mot de passe obligatoire** : pas de serveur sans secret.
2. **Écoute** sur `127.0.0.1` par défaut, port fixe ou éphémère (`0`).
3. **Statut** : `starting`, `ready`, `stopping`, `failed`.
4. **Dispatcher** : routes HTTP, upgrades WebSocket, CORS, compression, logs d'erreur.
5. **Construction des routes** (`createRoutes`) dans un scope applicatif.
6. **Après construction** :
   - `SessionRestart` : reprise des sessions interrompues ;
   - `Automation.run` : scheduler ;
   - `SessionSearchBuild` : index de recherche ;
   - réserve du port local du tunnel navigateur ;
   - statut `ready`.
7. **Arrêt** : `beginStopping`, fermeture des connexions, fermeture du scope, attente bornée.

Le serveur peut recevoir un `transform` (middleware supplémentaire) et un `Lifecycle` (callback après écoute).

### URLs

`ServerInfo.connectionURLs` produit les URLs locales (IPv4/IPv6) et distantes (tunnel, remote access). `GET /api/info` les expose avec le statut.

## 3. `createRoutes`

`packages/server/src/routes.ts` compose le graphe de services et l'API.

### Services applicatifs

`applicationServiceNodes` contient **47 nœuds** :

`App`, `CodeModeApi`, `ServerHandoff`, `CodeModeSnapshotFile`, `Global`, `FSUtil`, `Database`, `KV`, `Bus`, `PersistentPty`, `Shell.daemonNode`, `EventLogger`, `httpClient`, `Job`, `Project`, `Project.sweepNode`, `Worktree`, `Session`, `Instance`, `SessionTransfer`, `InstructionEntry`, `SdkPlugins`, `PluginUpdate`, `PermissionSaved`, `PtyTicket`, `BrowserTunnelGateway`, `Credential`, `EnvSecret`, `WellKnown`, `ServerPairing`, `SpaceStore`, `LocationServiceMap`, `LocationActivity`, `SessionRestart`, `Automation`, `BlobStore`, `VideoGeneration`, `SessionSearchBuild`, `Workspace`, `Environments`, `Machines`, `MachinesFlag`, `Identity`, `FileWatch`, `PushList`, `PushSender`, `PushWatcher`.

Les dépendances sont déclarées par `LayerNode` ; le builder détecte les cycles et compile dans l'ordre.

### Remplacements standard

`AppNodeBuilder.build(applicationServices, [...standard, ...overrides])` applique :

- `CodeModeApi` : fetch interne avec credential injecté ;
- `Database.configured` : chemin, mode mémoire ;
- `WorkspaceConnector` ;
- `PersistentPty.configured` ;
- `Bus.configured({ persist })` ;
- `App.configured` : version, canal ;
- `ModelsDev.configured` ;
- `httpFetch.replace(fetchLayer(options.fetch))` ;
- `Watcher`, `FileWatch`, `FileSystemSearch` ;
- `Global`, `Config`, `InstructionDiscovery`, `ShellSelect`, `Mcp`.

Ces remplacements permettent aux embedders de fournir leurs propres implémentations (tests, Workerd, desktop).

### Handler HTTP

`HttpApiBuilder.layer(Api, { openapiPath: "/openapi.json" })` est fourni par :

- les handlers (`handlers.ts`, 33 handlers) ;
- les middlewares de location (`locationMiddleware`, `sessionLocationMiddleware`, `formLocationMiddleware`) ;
- `authorizationLayer`, `schemaErrorLayer`, `ServerAuth.Config` ;
- `HttpRouter.provideRequest` (Database, Credential, PermissionSaved, PluginUpdate, Project, WellKnown, ServerInfo) ;
- `defectResponseLayer` ;
- `RemoteAccess.layer` ;
- `CorsConfig`.

### Handlers

`handlers.ts` fusionne : `Server`, `Debug`, `Migration`, `Location`, `Agent`, `Plugin`, `Session`, `Message`, `Model`, `Generate`, `Voice`, `Provider`, `Integration`, `WebSearch`, `Usage`, `Flag`, `Mcp`, `Credential`, `Project`, `Form`, `Permission`, `FileSystem`, `Command`, `Skill`, `Rpc`, `Event`, `Pty`, `PersistentPty`, `Shell`, `Reference`, `Worktree`, `Vcs`, `Config`.

`PersistentPtyHandler` sert aussi le groupe `server.experimental` (blob, artifact, automation, job, machine, push, space, env-secret, media, browser tunnel).

## 4. Boot d'une Location

Une Location n'est pas construite au démarrage du serveur. Elle l'est à la première demande qui la concerne :

1. `LocationServiceMap.get` résout la Location ;
2. compilation des globaux (stage 1) si nécessaire ;
3. compilation du graphe de la Location (stage 2) ;
4. enregistrement des plugins, lecture de la config, résolution providers/modèles, démarrage MCP, watchers ;
5. `LocationLifecycle` expose l'état.

Ce boot paresseux permet à un serveur de gérer plusieurs projets sans payer le coût de tous au démarrage.

## 5. Reprise

`installRestartContinuity(SessionRestart.Service)` :

- cherche les claims `time_suspended` non terminaux ;
- reprend les sessions concernées ;
- incrémente `resume_attempts` ;
- les sous-agents sont repris par leur job parent.

La reprise est **best-effort** : une erreur est loggée et la session reste claimée pour un prochain démarrage.

## 6. Workerd

`ServerWorkerd.create` construit les routes avec des remplacements :

- SQLite sur `DurableObjectStorage` ;
- `Identity.kvNode` ;
- `MachinesFlag.inline` ;
- `Workspace` avec `keepWarm: 0`, `pollInterval: null` et `setAlarm` ;
- `EnvironmentHost` et `CrossSpawnSpawner` indisponibles ;
- `Npm` non supporté ;
- `BlobStore` et `VideoGeneration` non supportés ;
- `ConfigPluginSource.empty` (plugins précompilés uniquement) ;
- `Image.configured` optionnel ;
- événements persistés (`events.persist: true`) ;
- watcher désactivé ;
- catalogue models.dev non fetché par défaut.

Le handler expose `fetch`, `alarm`, `webSocketMessage`, `webSocketClose`, `webSocketError`. Les liens machines utilisent l'hibernation WebSocket.

## 7. Simulation

`@opencode/simulation/backend` remplace la couche applicative quand `simulation` est actif. C'est un outil de test/développement, pas une surface produit.

## 8. Arrêt

1. `Status.beginStopping`.
2. Fermeture du dispatcher (plus de nouvelles requêtes).
3. `closeAllConnections`.
4. Fermeture du scope applicatif (ordre inverse des dépendances) :
   - sessions interrompues (`shutdown`, claim conservé) ;
   - jobs annulés ;
   - Locations fermées (watchers, MCP, PTY) ;
   - globaux libérés.
5. Le processus sort avec le code attendu (130 SIGINT, 143 SIGTERM).

`ShutdownDeadline` borne l'attente.

## 9. Fichiers de référence

- `packages/server/src/process.ts`, `routes.ts`, `api.ts`, `handlers.ts`, `fetch.ts`, `workerd.ts`, `workerd-machine-link.ts`.
- `packages/server/src/middleware/`, `src/auth.ts`, `src/fetch.ts`, `src/event-feed.ts`.
- `packages/server/src/handlers/`.
- `packages/protocol/src/api.ts`, `src/groups/`.

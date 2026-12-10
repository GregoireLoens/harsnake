# Cycle de vie et bootstrap

## 1. Le point d'entrée CLI

Le binaire `opencode` est un shim (`packages/cli/bin/opencode.cjs`) qui charge `packages/cli/src/index.ts` sous Bun. Le script d'entrée :

1. neutralise les proxies pour les requêtes locales (`NO_PROXY`/`no_proxy` avec `127.0.0.1`, `localhost`, `::1`) ;
2. supprime `OSC7577_TOKEN` de l'environnement pour qu'il ne fuite pas vers les enfants ;
3. appelle `ensurePluginRuntime()` pour préparer le runtime des plugins ;
4. traite le mode `OPENCODE_SSH_ASKPASS_PORT` (helper SSH) ;
5. construit la table des commandes avec des **handlers chargés paresseusement** (`import()` par commande) ;
6. installe les gestionnaires de crash, de profiling heap/CPU et de deadline d'arrêt ;
7. exécute `Runtime.run(Commands, Handlers, …)`.

Le chargement paresseux est structurant : `opencode --help` ne charge ni le serveur, ni la TUI, ni les providers.

## 2. Les commandes

La table est déclarée dans `packages/cli/src/index.ts` et les specs dans `packages/cli/src/commands/commands.ts`. Les handlers vivent dans `packages/cli/src/commands/handlers/`. On y trouve notamment :

`$` (TUI par défaut), `serve`, `run`, `acp`, `api`, `upgrade`, `uninstall`, `auth`, `login`, `logout`, `debug`, `mcp` (list/add/auth/logout), `plugin` (list/add/check/update/remove), `models`, `stats`, `mini`, `machine` (add/list/remove/update), `pair`, `reload`, `session` (list/delete/export/import), `service` (start/restart/status/stop/get/set/unset).

Chaque commande déclare ses flags et son handler dans le framework `packages/cli/src/framework/` (`Runtime`, `spec`, `flag`). Les détails sont dans `05-clients/cli.md`.

## 3. Résolution du serveur

Avant d'exécuter une commande qui parle au runtime, la CLI doit trouver un serveur. `packages/cli/src/services/server-connection.ts` gère trois cas :

### 3.1 `--server <url>`

Le client se connecte à l'URL donnée, récupère `server.info()` avec un timeout de 5 s et utilise le mot de passe fourni (`--password` ou credential local). `--server` et `--standalone` sont incompatibles.

### 3.2 Service managé

Par défaut, la CLI tente de découvrir un service local déjà élu :

- lit les fichiers de service (port, PID, version, URL, secret) ;
- vérifie que la version du serveur correspond à celle du client ; sinon, elle refuse de réutiliser le service (ou le remplace selon le mode) ;
- démarre le service en arrière-plan si nécessaire (`opencode service start`) ;
- injecte le mot de passe local (`opencode service get password`).

Le service est un processus détaché qui survit à la fermeture du terminal. Plusieurs clients (TUI, web, desktop) peuvent s'y connecter.

### 3.3 Serveur éphémère (`--standalone`)

La CLI lance un serveur enfant pour la durée de la commande, avec un pipe de readiness et un bail de propriété : EOF sur le pipe signifie que le parent est mort, et le serveur s'arrête. C'est le mode utilisé par les commandes one-shot et les tests.

## 4. Démarrage du serveur

`ServerProcess.start` (`packages/server/src/process.ts`) exécute les étapes suivantes :

1. **Vérification du mot de passe** : pas de serveur sans secret.
2. **Écoute** sur `127.0.0.1` (par défaut) et un port choisi (fixe ou éphémère).
3. **Construction du dispatcher** : routes HTTP, upgrades WebSocket (PTY, browser tunnel, MCP client, machine link, pairing), CORS, compression.
4. **Statut** : `Status` expose `starting`, `ready`, `stopping` pour que les clients attendent.
5. **Construction des routes** (`createRoutes`) :
   - services applicatifs globaux (Database, Bus, Job, Session, LocationServiceMap, Automation, etc.) ;
   - remplacements standard (config, base, watcher, PTY, MCP, fetch) ;
   - `HttpApiBuilder.layer(Api)` avec les handlers Protocol ;
   - middlewares : Authorization, SchemaError, Location, SessionLocation, FormLocation, DefectResponse ;
   - `RemoteAccess` et `V1Migration`.
6. **Après construction** :
   - installe la continuité de redémarrage (`SessionRestart`) ;
   - lance `Automation.run` (cron/push) ;
   - lance la construction initiale de l'index de recherche de sessions ;
   - réserve le port local pour le tunnel navigateur ;
   - marque le statut `ready`.
7. **Arrêt** : `shutdown` ferme les connexions, arrête les services dans l'ordre des dépendances, publie les événements d'arrêt et laisse les sessions interrompues reprenables.

Le serveur peut aussi être **embarqué** (`createEmbeddedRoutes`) sans Basic auth : l'embedder fournit son propre contrôle d'accès et un provider `Instance` par session.

## 5. Reprise après crash

La reprise est un point central du design :

- au début d'un drain, `SessionExecution` publie `session.execution.started` **et écrit un claim** dans la même transaction ;
- un terminal normal (`succeeded`, `failed`, `interrupted` par l'utilisateur) libère le claim ;
- une interruption **shutdown** conserve le claim et la ligne de job en cours ;
- au démarrage, `SessionRestart` cherche les claims sans terminal et reprend les sessions concernées ;
- les sous-agents ont leur propre chemin de récupération : le job parent possède la reprise des enfants.

Le claim est un **marqueur de récupération**, pas un verrou distribué : il ne garantit ni l'exactly-once ni le fencing multi-serveurs.

## 6. Initialisation d'une Location

Quand une session est utilisée pour la première fois :

1. `Instance.provide(session)` demande les services de `session.location`.
2. `LocationServiceMap.get` compile les globaux (stage 1) si nécessaire.
3. `Instance.layer` compile le graphe de la Location (stage 2).
4. Les plugins internes s'enregistrent, la config est lue, les providers/modèles sont résolus, les serveurs MCP démarrent, les watchers s'installent.
5. `LocationLifecycle` expose l'état et permet un `shutdown` propre.

Le boot est **paresseux** : ouvrir un projet ne démarre pas tous ses MCP tant que la session n'en a pas besoin. Les plugins, eux, se chargent en arrière-plan et les handlers ne les attendent jamais.

## 7. Arrêt propre

L'arrêt suit l'ordre inverse des dépendances :

1. les clients sont déconnectés (SSE fermés) ;
2. les exécutions de session sont interrompues avec la raison `shutdown` (claim conservé) ;
3. les jobs et shells sont annulés via le daemon ;
4. les instances de Location sont fermées (watchers, MCP, PTY) ;
5. les globaux sont libérés (bus, base, environnements) ;
6. le processus sort avec le code attendu (130 pour SIGINT, 143 pour SIGTERM).

`ShutdownDeadline` borne l'attente : un service bloqué ne doit pas empêcher l'arrêt indéfiniment.

## 8. Modes de déploiement

| Mode | Démarrage | Usage |
| --- | --- | --- |
| `opencode` | TUI + service managé | usage quotidien |
| `opencode serve` | serveur seul au premier plan | debug, intégration, conteneur |
| `opencode --standalone` | serveur enfant éphémère | commandes one-shot, scripts |
| `opencode service start` | service détaché | multi-clients, desktop, web |
| Desktop | serveur intégré + fenêtre Electron | application native |
| `opencode2` (Rust) | client Rust + serveur | alternative performante |

## 9. Points d'observation

- Logs : `Effect.logInfo`/`logError` avec annotations (`role: "cli"`, `sessionID`, etc.).
- Profiling : `Heap.listen`, `CpuProfile.listen`, `debug heap-dump`.
- Statut : `GET /api/server` et `Status`.
- Événements d'installation : `InstallationEvent.UpdateAvailable`/`Updated`, poussés par le service de mise à jour.

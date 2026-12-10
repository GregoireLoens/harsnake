# Protocole HTTP

## 1. Rôle

`packages/protocol` (`@opencode/protocol`, 2.5.1) est la **description déclarative** de la surface HTTP du serveur. Il ne contient aucune implémentation métier : il assemble des schémas de `@opencode/schema`, déclare les groupes et endpoints avec `effect/http-api`, produit un client typé et génère `openapi.json`.

La règle de dépendance est stricte :

```text
schema  ←  protocol  ←  server
```

- `protocol` ne dépend **pas** de `core` ;
- les services concrets (Location, Session, Config…) sont injectés par le serveur via des **clés de contexte** et des middlewares ;
- `client` est généré à partir de `protocol` et ne dépend jamais de Core ni de Server.

## 2. Composition de l'API

`packages/protocol/src/api.ts` construit l'API avec `HttpApi.make("server")` :

```ts
makeApi(...groups)
makeDefaultApi()
```

Groupes montés (préfixe de nom `server.<domaine>`) :

| Groupe | Domaine |
| --- | --- |
| `server.server` | info serveur, statut, OpenAPI |
| `server.debug` | diagnostics, heap dump |
| `server.migration` | migration V1 |
| `server.location` | Location, reload |
| `server.agent` | agents |
| `server.plugin` | plugins, bundles GUI |
| `server.session` | session (le plus gros groupe : ~45 endpoints) |
| `server.message` | messages |
| `server.model` | modèles et défaut |
| `server.generate` | génération texte/image/vidéo |
| `server.voice` | voix |
| `server.provider` | providers |
| `server.integration` | intégrations et connexions |
| `server.websearch` | recherche web |
| `server.usage` | limites d'usage |
| `server.flag` | flags expérimentaux |
| `server.credential` | credentials OAuth |
| `server.form` | formulaires/questions |
| `server.permission` | permissions et règles sauvegardées |
| `server.fs` | lecture, listage, find, watch |
| `server.command` | commandes slash |
| `server.skill` | skills |
| `server.rpc` | RPC plugins |
| `server.event` | flux SSE |
| `server.pty` | PTY simples |
| `server.experimental` | blob, artifact, automation, job, machine, push, space, env-secret, media, browser tunnel |
| `server.shell` | shells disponibles |
| `server.mcp` | serveurs MCP |
| `server.reference` | références |
| `server.project` | projets |
| `server.worktree` | worktrees |
| `server.vcs` | Git/VCS |
| `server.config` | configuration |

Le groupe `server.experimental` est un fourre-tout historique : il est implémenté par `PersistentPtyHandler` côté serveur, ce qui explique que son nom de handler ne corresponde pas à tous ses endpoints.

## 3. Convention d'un endpoint

```ts
HttpApiEndpoint.get("provider.list", "/api/provider", {
  query: ...,
  success: Location.response(Provider.Info),
  error: ProviderNotFoundError,
}).annotate(OpenApi.annotations({ identifier: "provider.list", summary: "..." }))
```

Règles :

- **nom** : `<groupe>.<action>` (`session.create`, `permission.reply`, `mcp.connect`) ;
- **chemin** : `/api/...`, kebab-case, identifiants brandés en paramètres (`:sessionID`, `:requestID`) ;
- **payload** : schéma Effect décodé à la frontière ; un payload invalide devient `InvalidRequestError` (400) ;
- **succès** : souvent `Location.response(data)` qui enveloppe `{ location, data }` ;
- **suppression** : `HttpApiSchema.NoContent` (204) ;
- **erreurs** : classes `Schema.TaggedError` avec `httpApiStatus` ;
- **documentation** : `OpenApi.annotations` obligatoire pour les endpoints publics.

### Réponses localisées

`Location.response(schema)` renvoie :

```json
{
  "location": { "directory": "/repo", "workspaceID": "wrk_..." },
  "data": { ... }
}
```

Le client peut ainsi savoir **où** la lecture a été faite, ce qui compte quand un même serveur gère plusieurs Locations.

### Filtres de location

Les endpoints qui acceptent une Location passent `LocationQuery` (`directory`, `workspaceID`). Les middlewares résolvent la Location avant le handler et la placent dans le contexte ; le handler n'a pas à parser lui-même les chemins.

## 4. Erreurs

`packages/protocol/src/errors.ts` contient 43 erreurs typées, chacune avec un statut HTTP :

| Statut | Erreurs représentatives |
| --- | --- |
| 400 | `InvalidRequestError`, `InvalidCursorError`, `RpcError`, `FormInvalidAnswerError` |
| 401 | `UnauthorizedError` |
| 403 | `ForbiddenError` |
| 404 | `LocationNotFoundError`, `SessionNotFoundError`, `MessageNotFoundError`, `ProviderNotFoundError`, `AgentNotFoundError`, `SkillNotFoundError`, `McpServerNotFoundError`, `CommandNotFoundError`, `PermissionNotFoundError`, `FormNotFoundError`, `PtyNotFoundError`, `ShellNotFoundError`, `ModelNotFoundError`, `AutomationNotFoundError`, `ArtifactNotFoundError`, `MachineNotFoundError`, `PushDeviceNotFoundError`, `ProjectNotFoundError`, `FileNotFoundError`, `PluginNotFoundError`, `CredentialNotFoundError` |
| 409 | `ConflictError`, `SessionBusyError`, `FormAlreadySettledError` |
| 422 | `UnsupportedModelError` |
| 500 | `UnknownError`, `CommandExecutionError`, `RpcInternalError` |
| 501 | `PtyFeatureUnsupportedError` |
| 502 | `ProviderRequestError`, `SkillLoadError` |
| 503 | `ServiceUnavailableError` |

Le serveur transforme les erreurs inattendues en `UnknownError` avec une référence (`ref`) pour la corrélation dans les logs, au lieu du 500 vide d'Effect (`DefectResponse`).

## 5. Middlewares

### Déclarés dans Protocol

- `Authorization` : vérifie Basic, `auth_token`, cookie ou session ;
- `SchemaErrorMiddleware` : transforme les erreurs de décodage en `InvalidRequestError` et les erreurs d'encodage en `UnknownError`.

### Injectés par le serveur

Protocol déclare des **clés de contexte** que le serveur fournit :

- `locationMiddleware` : résout et fournit la Location ;
- `sessionLocationMiddleware` : résout la session puis sa Location (routes `/api/session/:sessionID/...`) ;
- `formLocationMiddleware` : résout la session d'un formulaire, avec le cas `sessionID === "global"` pour les élicitations MCP.

Cette inversion évite à Protocol de dépendre des services de Core.

## 6. SSE

Le flux est déclaré dans `packages/protocol/src/groups/event.ts` :

```ts
HttpApiEndpoint.get("event.subscribe", "/api/event", {
  query: { types?: string[] },
  success: HttpApiSchema.StreamSse({ data: EventSchema }),
})
```

- le schéma agrège `EventManifest.ServerDefinitions`, `Space.Event.Definitions`, les événements `rpc.*` et `server.connected` ;
- le premier événement est toujours `server.connected` ;
- `types` filtre les types délivrés ;
- les événements `rpc.*` et `Space.Event.Definitions` sont injectés par l'extension du feed côté serveur, pas par le bus public.

Le journal d'une session est exposé séparément par le groupe `session` (`session.log`), avec un curseur `after` et un mode `follow`.

## 7. WebSocket

Les upgrades ne passent pas par `HttpApi` : ils sont montés à la main par `handleRaw` dans le serveur. Endpoints :

| Chemin | Usage |
| --- | --- |
| `/api/pty/:ptyID/connect` | PTY simple |
| `/api/experimental/persistent-pty/:id/connect` | PTY persistant (ticket, curseur, takeover) |
| `/api/experimental/mcp/client` (+ `/token`) | serveur MCP client (outils du client vers le serveur) |
| `/api/experimental/machine/link` | lien machine (workers distants) |
| `/api/experimental/browser/tunnel` | tunnel navigateur |

Les tickets signent l'accès et évitent de mettre le mot de passe dans une URL.

## 8. Codegen

`packages/protocol/src/client.ts` définit `ClientApi` :

- `groupNames` : les groupes exposés au client ;
- `clientNamespace` : range `/api/experimental/*` sous `client.experimental` ;
- `deprecatedClientPaths` : alias historiques ;
- `OMIT_FROM_PROMISE_CLIENT` / `OMIT_FROM_EFFECT_CLIENT` : endpoints non générés (WebSocket, machines, legacy).

Le script `packages/protocol/script/generate-openapi.ts` :

1. `OpenApi.fromApi(ClientApi)` ;
2. `stabilizeOpenApi` : noms de composants anonymes remplacés par un hash de leur forme canonique, composants triés ;
3. `liftParameterDescriptions` : descriptions de paramètres replacées au bon endroit ;
4. formatage Prettier ;
5. écriture de `packages/protocol/openapi.json` ;
6. `--check` échoue si le fichier est périmé.

Le client est généré dans `packages/client/src/promise/generated/` et `packages/client/src/effect/generated/` par `packages/client/script/generate.ts`.

## 9. Compatibilité

- Les endpoints expérimentaux vivent sous `/api/experimental/*` et **peuvent changer sans alias**.
- Les renommages d'API publiées conservent un alias `@deprecated` jusqu'à la mineure suivante (`deprecatedClientPaths`).
- Les champs inconnus sont ignorés à la lecture (`onExcessProperty: "ignore"`) pour permettre les déploiements progressifs.
- Le serveur peut être plus récent que le client : les clients doivent tolérer des champs supplémentaires et des erreurs inconnues.
- `GET /openapi.json` sert la référence complète ; en mode embarqué, l'embedder contrôle l'accès.

## 10. Exemples de surface

### Session

```text
POST   /api/session                         créer
GET    /api/session                         lister
GET    /api/session/:sessionID              lire
PATCH  /api/session/:sessionID              renommer / métadonnées
DELETE /api/session/:sessionID              supprimer
POST   /api/session/:sessionID/prompt       promouvoir un prompt
POST   /api/session/:sessionID/interrupt    interrompre
GET    /api/session/:sessionID/message      messages
GET    /api/session/:sessionID/log          journal durable
POST   /api/session/:sessionID/revert       revert
POST   /api/session/:sessionID/fork         fork
```

### Permissions

```text
GET    /api/session/:sessionID/permission
POST   /api/session/:sessionID/permission
POST   /api/session/:sessionID/permission/:requestID/reply
GET    /api/permission/saved
PATCH  /api/permission/saved/:id
DELETE /api/permission/saved/:id
```

### Fichiers

```text
GET  /api/fs/read/*
GET  /api/fs/list
GET  /api/fs/find
POST /api/experimental/fs/write
POST /api/experimental/fs/watch
DELETE /api/experimental/fs/watch
```

La liste exhaustive est en annexe (`09-annexes/endpoints.md`).

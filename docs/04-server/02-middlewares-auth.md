# Middlewares, authentification et erreurs

## 1. Chaîne HTTP

```text
Requête
  └─ RequestSite (refus cross-site)
  └─ compression
  └─ CORS
  └─ logger d'erreurs
  └─ HttpApiBuilder (routes)
       ├─ Authorization
       ├─ SchemaError
       ├─ Location / SessionLocation / FormLocation
       ├─ handler
       └─ DefectResponse
```

Les upgrades WebSocket sont traités avant `HttpApi` par `handleRaw`.

## 2. Authentification

`packages/server/src/auth.ts` définit `ServerAuth.Config` :

- utilisateur `opencode` ;
- mot de passe optionnel (mais obligatoire pour `ServerProcess.start`).

### Mécanismes acceptés

| Mécanisme | Usage |
| --- | --- |
| Basic `opencode:<password>` | clients, CLI, SDK |
| `?auth_token=<token>` | liens qui ne peuvent pas poser d'en-tête |
| cookie de session | navigateur |
| session signée | après login |
| ticket de fichier | téléchargement d'un fichier machine |
| ticket PTY/MCP | WebSocket |
| lien de pairing | appairage |

### Sessions

- jeton `timestamp.mac` signé HMAC ;
- clé dérivée du mot de passe ;
- cookie `opencode_session_<port>` (ou `opencode_session`), pour ne pas mélanger deux serveurs locaux sur le même hôte ;
- durée **400 jours** (`SESSION_COOKIE_SECONDS`).

### Tickets

- ticket de fichier signé sur l'expiration et le **chemin exact** ;
- validité **1 heure** (`FILE_TICKET_TTL_SECONDS`) ;
- un ticket ne donne accès qu'au chemin signé.

### Exceptions

`authorizationLayer` laisse passer :

- les routes ticketées (`pty.connect`, `persistentPty.connect`, `mcp.client`) ;
- le lien de pairing ;
- l'upgrade `machine.link` (auth dans le handshake) ;
- les tickets de fichier machine ;
- l'upgrade du tunnel navigateur.

Tout le reste exige Basic, `auth_token`, cookie ou session.

Le challenge `WWW-Authenticate` n'est ajouté que pour les clients non-navigateur ou les navigations, pour ne pas bloquer l'écran de connexion web.

## 3. CORS et origine

`packages/server/src/cors.ts` :

- `http://localhost:*` et `http://127.0.0.1:*` autorisés ;
- `oc://renderer` (desktop) ;
- `tauri://localhost`, `http://tauri.localhost`, `https://tauri.localhost` ;
- domaines `*.opencode.ai` ;
- origines supplémentaires via `cors` (config/service).

`isAllowedRequestOrigin` exige que l'origine corresponde à l'hôte ou soit dans la liste. Une requête sans origine (CLI, curl) est autorisée.

`RequestSite.middleware` refuse les requêtes navigateur **cross-site** même si l'origine est autorisée, pour limiter le CSRF.

## 4. Localisation

Trois middlewares résolvent le contexte :

- `LocationMiddleware` : `directory`/`workspaceID` → Location ;
- `SessionLocationMiddleware` : `:sessionID` → session → Location ;
- `FormLocationMiddleware` : `:formID` ou `sessionID` → session, avec le cas `"global"` pour les élicitations MCP.

Ils placent la Location dans le contexte ; les handlers n'ont pas à parser les chemins.

## 5. Erreurs

### `SchemaErrorMiddleware`

- erreur de **décodage** d'entrée → `InvalidRequestError` (400) ;
- erreur d'**encodage** de sortie → `UnknownError` (500) avec une `ref` ;
- les détails sont loggés, pas renvoyés bruts au client.

### `DefectResponse`

Remplace le 500 vide d'Effect par un `UnknownError` exploitable :

```json
{ "_tag": "UnknownError", "message": "...", "ref": "..." }
```

La `ref` permet de retrouver la trace dans les logs.

### Journalisation

- les URLs sont **redactées** (`REDACTED_URL_PARAMS` : `auth_token`, ticket de fichier machine, paramètres par défaut d'Effect) ;
- les erreurs 4xx ne sont pas loggées comme des erreurs serveur ;
- les 5xx sont loggées avec la cause.

## 6. Redaction

`request-tracing.ts` :

- `UrlParams.CurrentRedactedNames` passé à `HttpServer` ;
- les tokens de query ne doivent jamais apparaître dans les logs, les traces ou les messages d'erreur ;
- les headers `Authorization` ne sont pas loggés.

## 7. Auth côté clients

- **CLI** : Basic avec `OPENCODE_PASSWORD` ou credential local ; `--server` accepte une URL et un mot de passe.
- **App web** : `auth_token` dans l'URL, ou formulaire, ou pairing ; les credentials sont testés avant sauvegarde.
- **Desktop** : le sidecar garde le mot de passe dans le processus main ; le renderer ne reçoit que l'origine.
- **SDK** : l'embedder fournit son propre contrôle d'accès ; `createEmbeddedRoutes` n'ajoute pas de Basic auth.

## 8. Sécurité

1. Pas de serveur sans mot de passe en mode processus.
2. Un cookie de session ne doit pas être partagé entre ports.
3. Un ticket est limité au chemin et à une heure.
4. Une origine autorisée ne suffit pas : `RequestSite` bloque le cross-site.
5. Les tokens ne doivent jamais être loggés.
6. L'embedder est responsable de l'accès ; ne pas exposer `createEmbeddedRoutes` sans protection.
7. Le mode `--standalone` utilise un pipe de readiness et un bail : EOF = arrêt.

## 9. Fichiers de référence

- `packages/server/src/auth.ts`, `cors.ts`, `request-site.ts`, `request-tracing.ts`.
- `packages/server/src/middleware/authorization.ts`, `schema-error.ts`, `defect-response.ts`, `form-location.ts`, `session-location.ts`.
- `packages/server/src/fetch.ts`, `process.ts`.
- `packages/protocol/src/middleware/schema-error.ts`.

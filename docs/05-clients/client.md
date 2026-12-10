# Client TypeScript

## 1. Rôle

`@opencode/client` (2.5.1) est le client HTTP/SSE/RPC partagé par la CLI, la TUI, l'app web, le desktop et le SDK. Il ne dépend **jamais** de Core ni de Server : il ne connaît que `@opencode/schema` et `@opencode/protocol`.

## 2. Exports

| Export | Contenu |
| --- | --- |
| `.` / `./promise` | client Promise |
| `./promise/api` | familles d'API |
| `./service` | découverte/gestion du service local |
| `./solid` | connexion Solid, stores de données, PTY, rétention |
| `./effect` | client Effect |
| `./effect/api` | API Effect |
| `./effect/service` | service Effect |
| `./mcp` | client MCP |

`effect` et `solid-js` sont des **peers optionnels** : un consommateur Promise n'a pas besoin d'Effect, un consommateur Solid n'a pas besoin de la TUI.

## 3. Client généré

- `src/promise/generated/client.ts` ;
- `src/effect/generated/` ;
- produits par `packages/client/script/generate.ts` à partir de `@opencode/protocol/client` et des schémas ;
- `promise/api.ts` expose les familles `agent`, `command`, `config`, `credential`, `event`, `generate`, `integration`, `mcp`, `model`, `plugin`, `permission`, `provider`, `reference`, `websearch`, `session`, `skill`, `vcs`, `worktree`.

Le transport utilise `fetch`, joint `baseUrl`, et normalise les erreurs :

`ClientError` avec raisons `Transport`, `UnexpectedStatus`, `UnsupportedContentType`, `MalformedResponse`, `SseEventTooLarge`.

SSE plafonné à **16 Mio** par événement ; au-delà, le flux échoue.

## 4. Service local

`src/service.ts`, `service-probe.ts`, `service-contender.ts`, `service-timing.ts`, `service-version.ts` :

- fichier par défaut `${XDG_STATE_HOME:-~/.local/state}/opencode/service.json` ;
- auth Basic username `opencode` ;
- sonde `/api/info` ;
- états `ready`, `waiting`, `failed` ;
- décision `reuse`, `wait`, `replace`, `fail` ;
- `ensure()` démarre `opencode serve --service` si nécessaire ;
- `stop()` avec option PTY `clear` ou `handoff` ;
- vérification de version.

## 5. Connexion Solid

`src/solid/connection.ts` :

- états `connected`, `connecting`, `reconnecting` ;
- attend `server.connected` comme poignée de main ;
- timeout de connexion **2 s** ;
- délai de reconnexion **1 s** ;
- watchdog d'inactivité **45 s** ;
- seuil de premier plan **20 s** ;
- flush **10 ms** ;
- historique de **50** événements ;
- `onActivity` (keepalives) ;
- `resync` au retour de veille, réseau ou changement d'endpoint ;
- invalidation des caches à la reconnexion.

## 6. SharedEvents

`src/shared-events.ts` :

- un seul flux SSE fan-outé vers plusieurs abonnés ;
- capacité **4096** ;
- filtrage par types ;
- diffusion des keepalives comme activité ;
- un abonné lent peut être décroché.

## 7. Données Solid

`src/solid/data.ts` :

- store Solid alimenté par les événements ;
- lectures API paginées ;
- pont entre pages ;
- temporisation de stabilisation ;
- rétention.

`src/solid/retention.ts` et `usage.ts` complètent.

## 8. PTY

`src/solid/pty.ts` et `src/pty-handoff.ts` :

- connexion WebSocket au PTY persistant ;
- ticket, curseur, attachment, takeover ;
- `input_protocol=1` ;
- handoff entre serveurs/clients.

## 9. RPC

`src/promise/rpc.ts`, `src/effect/rpc.ts`, `src/rpc-runtime.ts` :

- appels `/api/rpc/:rpcID/:method` ;
- événements `rpc.<id>.<name>` filtrés via le SSE partagé ;
- transport typé pour les plugins.

## 10. MCP

`src/mcp.ts` :

- client MCP côté OpenCode ;
- WebSocket `/api/experimental/mcp/client` ;
- token ;
- outils `tui_*`.

## 11. Médias

`src/promise/media.ts` :

- références `media:<hash>` ;
- lecture via l'API ;
- `fileStreamUrl` seulement sans mot de passe ;
- URL à ticket pour les fichiers d'une machine appairée.

## 12. Utilisation

```ts
import { OpenCode } from "@opencode/client"

const client = OpenCode.make({
  baseUrl: "http://127.0.0.1:4096",
  headers: { Authorization: `Basic ${btoa("opencode:secret")}` },
})

const session = await client.session.create({ location: { directory: "/repo" } })
await client.session.prompt({ sessionID: session.id, text: "Hello" })

for await (const event of client.event.subscribe()) {
  console.log(event.type)
}
```

## 13. Invariants

1. Le client ne dépend pas de Core/Server.
2. Un flux SSE est unique par serveur, fan-outé localement.
3. Une coupure déclenche un resync, pas un replay implicite.
4. Un token n'est jamais loggé.
5. Un événement trop gros fait échouer le flux.
6. Le service local est découvert, pas supposé.

## 14. Fichiers de référence

- `packages/client/src/` : `promise/`, `effect/`, `solid/`, `service.ts`, `shared-events.ts`, `pty-handoff.ts`, `mcp.ts`, `rpc-runtime.ts`.
- `packages/client/package.json`.
- `packages/protocol/src/client.ts`.
- `packages/client/script/generate.ts`.

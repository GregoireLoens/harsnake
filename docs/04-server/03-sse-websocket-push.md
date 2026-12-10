# SSE, WebSocket et notifications push

## 1. SSE : `GET /api/event`

`packages/server/src/event-feed.ts` + `handlers/event.ts` :

- abonnement au bus (live) ;
- capacité **4096** par abonné (`Queue.dropping`) ;
- si la file déborde, le flux **échoue** (`SubscriberOverflowError`) au lieu de perdre silencieusement des événements ;
- encodage `data: <json>\n\n` ;
- extension `SpaceStore` pour les événements d'espace ;
- heartbeat toutes les **15 s** ;
- événement initial `server.connected` avec l'identifiant du stream ;
- fermeture propre à la déconnexion.

Le flux est **volatil** : un consommateur lent perd des événements et doit se resynchroniser. Le journal durable (`/api/session/:id/log`) est la source pour le replay.

### Client

`packages/client/src/solid/connection.ts` :

- attend `server.connected` ;
- flush par lots de 10–16 ms ;
- timeout de connexion 2 s ;
- watchdog d'inactivité 45 s ;
- reconnexion après 1 s ;
- resync au retour de veille ou changement d'endpoint ;
- invalidation des caches à la reconnexion.

## 2. WebSocket

Les upgrades sont montés par `handleRaw` dans `ServerProcess`. Chaque endpoint a son authentification.

### PTY simple

`/api/pty/:ptyID/connect` :

- valide l'origine CORS, le ticket ou les credentials ;
- attache le PTY ;
- rejoue les chunks depuis un curseur ;
- transmet les entrées décodées ;
- `handlers/pty-socket.ts` sérialise les frames sortantes (replay, live, close).

### PTY persistant

`/api/experimental/persistent-pty/:id/connect` :

- ticket signé ;
- curseur de replay ;
- attachment et takeover ;
- `input_protocol=1` ;
- frames plafonnées à 8 Mio ;
- survit à la déconnexion du client et au redémarrage du serveur (démon).

### MCP client

`/api/experimental/mcp/client` (+ `/token`) :

- expose les outils OpenCode à un client externe ;
- token dédié ;
- utilisé par la TUI (`tui_*`) et les éditeurs.

### Machine link

`/api/experimental/machine/link` :

- lien worker distant ;
- authentification dans le handshake (Noise) ;
- `workerd-machine-link.ts` fournit l'équivalent Workerd avec `WebSocketPair` et hibernation.

### Browser tunnel

`/api/experimental/browser/tunnel` :

- tunnel TCP/HTTP/WebSocket pour le navigateur ;
- relayé par le RPC authentifié ;
- pas de fallback réseau direct ;
- chunks de 64 Kio.

## 3. Push

Les notifications push permettent à un téléphone de recevoir :

- une demande de permission ;
- un formulaire/question ;
- la fin ou l'échec d'un turn ;
- une notification d'un plugin.

### Enregistrement

```text
PUT    /api/experimental/push/device/:deviceID
DELETE /api/experimental/push/device/:deviceID
PATCH  /api/experimental/push/device/:deviceID
PUT    /api/experimental/push/device/:deviceID/session/:sessionID
DELETE /api/experimental/push/device/:deviceID/session/:sessionID
PUT    /api/experimental/push/session/:sessionID
DELETE /api/experimental/push/session/:sessionID
PUT    /api/experimental/push/settings
GET    /api/experimental/push
```

`deviceID` est un UUID canonique choisi par le téléphone. L'enregistrement contient :

- `callbackURL` (relay HTTPS, sans identifiants) ;
- `expiresAt` ;
- `publicKey` (clé du téléphone) ;
- `platform` (`android`/`ios`) ;
- `name` ;
- `settings.default` (`all`, `attention`, `none`).

### Chiffrement

`push/crypto.ts` :

- échange de clés (agreement) ;
- boîte chiffrée par notification ;
- le relais ne voit jamais le contenu ;
- le serveur conserve `phoneKey`, `serverKey`, `secret` dans le KV (`push:device:<id>`).

### Message

Enveloppe :

```json
{
  "v": 1,
  "type": "permission | form | turn | plugin",
  "id": "...",
  "time": 1795644290720,
  "sessionID": "ses_...",
  "directory": "/repo",
  "attention": true,
  "title": "...",
  "body": "...",
  "data": { ... }
}
```

- `id` : un message ultérieur avec le même id remplace le précédent ; `clear` le retire ;
- `title`/`body` : toujours utilisables seuls ;
- `data` : facts pour l'app (requestID, formID, action, resources, décisions, source, outcome, erreur…).

### Types

| Type | Déclencheur | Données |
| --- | --- | --- |
| `permission` | `permission.asked` | requestID, replySessionID, action, resources, save, decisions |
| `form` | formulaire de question | formID, replySessionID, kind, fields, inlineReply |
| `turn` | fin/échec d'un turn top-level | outcome, messageID, idleMessageID, text, error |
| `plugin` | plugin | données libres |
| `clear` | retrait | id |

Un turn terminé n'est pas notifié tant qu'un sous-agent de la session tourne encore. Un turn échoué est toujours notifié.

### Niveaux

- `all` : tout ;
- `attention` : seulement les notifications qui nécessitent une personne (permission, form) ;
- `none` : rien.

Les cloches par session (`push:session:<id>`) permettent de couper une session précise.

### Worker

`PushWatcher` observe les événements de session et construit les notifications ; `PushSender` chiffre et envoie ; `PushList` gère les appareils. Un téléphone qui répond « gone » est retiré, sauf s'il s'est réenregistré entre-temps.

## 4. Robustesse

1. Un abonné SSE lent fait échouer son flux, pas le serveur.
2. Un keepalive de 15 s évite les coupures de proxy.
3. Un WebSocket sans ticket/credentials est refusé.
4. Un push sans appareil ne fait rien.
5. Un message push trop gros est tronqué (`truncated: true`) ou omis.
6. Un relais qui répond `gone` désinscrit l'appareil.

## 5. Fichiers de référence

- `packages/server/src/event-feed.ts`, `handlers/event.ts`, `handlers/pty-socket.ts`, `handlers/pty.ts`, `handlers/machine.ts`, `workerd-machine-link.ts`.
- `packages/core/src/push/` (`list.ts`, `sender.ts`, `watcher.ts`, `crypto.ts`).
- `packages/schema/src/push.ts`.
- `packages/protocol/src/groups/event.ts`, `pty.ts`, `persistent-pty.ts`, `mcp.ts`, `machine.ts`, `experimental/browser-tunnel.ts`, `push.ts`.
- `specs/v2/push.md`.

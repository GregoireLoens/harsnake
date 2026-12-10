# Environnements, PTY et machines

## 1. Environment

`packages/core/src/environment/` expose `@opencode/Environment` et `@opencode/Environments` : une abstraction du **plan d'exécution** où les fichiers, processus et chemins existent.

| Driver | Où | Usage |
| --- | --- | --- |
| `local` | processus hôte | serveur local, desktop |
| `bare` | runtime sans exécution | Workerd, embedders limités |
| `memory` | mémoire | tests |
| machine | machine distante | appairage |
| workspace | workspace connecté | environnements distants |

`Environment.make` combine un driver et des options. `EnvironmentHost` gère les processus enfants, `environment/files.ts` normalise les erreurs (`NotFound`, `WrongKind`, `Failed`) et les `FileInfo`.

`Environments.get` :

- résout une Location sans la démarrer ;
- choisit local/machine/workspace ;
- n'entretient pas de lease au-delà d'une opération ;
- expose `has` et `availability`.

Les outils (`shell`, `read`, `write`, `machine`) consomment l'environnement résolu, pas le disque du serveur.

## 2. Machines

`packages/core/src/machine/` expose `@opencode/Machines` : appairage et pilotage de machines distantes via **Iroh/Noise**.

### Fichiers

- `machines.ts` : service ;
- `driver.ts` : driver d'environnement distant ;
- `frames.ts`, `wire.ts`, `mux.ts` : protocole ;
- `identity.ts`, `noise.ts`, `x25519.ts` : cryptographie ;
- `iroh.ts`, `iroh-binding.ts` : transport ;
- `join.ts`, `link.ts` : appairage et lien ;
- `worker-client.ts` : client worker ;
- `sql.ts` : table `machine`.

### Modèle

- table `machine` : `id`, `key`, `time_created`, index unique `machine_key_idx` ;
- invitation dans le KV (`machine.invite:<id>`, TTL **5 min**) ;
- `INVITE_TTL = 5 * 60_000` ;
- `add` valide un nom, `remove` coupe liens et processus ;
- `get` retourne un environnement même hors ligne (`NotSent`) ;
- `serve` accepte un worker après preuve de clé ;
- `transferPolicy` adapte la taille des chunks et le gate d'écriture.

### API

```text
GET  /api/experimental/machine
POST /api/experimental/machine
GET  /api/experimental/machine/:name
PATCH /api/experimental/machine/:name
DELETE /api/experimental/machine
POST /api/experimental/machine/:name/update
GET  /api/experimental/machine/file/list
GET  /api/experimental/machine/file/read
GET  /api/experimental/machine/file/ticket
WebSocket /api/experimental/machine/link
```

Outils : namespace `machine` (`list`, `copy`, `move`, `forward`, `unforward`).

### Sécurité

- appairage explicite avec preuve de clé (Noise) ;
- invitations à durée courte ;
- tickets de fichier signés ;
- un worker distant ne reçoit que ce que le lien autorise ;
- un `machine.link` non authentifié est refusé.

## 3. PTY simple

`packages/core/src/pty/` expose `@opencode/Pty` :

- `create` : sélectionne le shell (`ShellSelect`) et l'environnement ;
- `attach` : retourne un flux et des abonnés ;
- `write` : envoie des bytes ;
- `remove` : termine ;
- `notifyEnd` : diffuse la fin.

Implémentations : `pty.bun.ts`, `pty.node.ts`, `pty.workerd.ts` (non supporté ou limité).

Endpoints :

```text
POST   /api/pty
GET    /api/pty/:ptyID
DELETE /api/pty/:ptyID
GET    /api/pty/:ptyID/connect-token
WebSocket /api/pty/:ptyID/connect
```

Le WebSocket valide l'origine CORS, le ticket ou les credentials, attache le PTY, rejoue les chunks et transmet les entrées décodées. `handlers/pty-socket.ts` sérialise les frames sortantes dans une queue unique (replay, live, close).

## 4. PTY persistant

`packages/core/src/persistent-pty/` expose `@opencode/PersistentPty` : terminaux qui survivent à la déconnexion du client et au redémarrage du serveur.

### Démon

`packages/process-daemon` (`opencode-pty`, Rust 0.6.0) :

- protocole **version 9** ;
- frames plafonnées à **8 Mio** ;
- fichiers `service.json` et `service.lock` dans `${XDG_STATE_HOME:-~/.local/state}/opencode/pty` ;
- sockets Unix dans `/tmp/opencode-pty-<uid>/` (`OPENCODE_PTY_SOCKET_DIR`) ;
- un démon n'a **qu'un propriétaire** ;
- le serveur doit le revendiquer sous **5 s** par une enveloppe `own` authentifiée ;
- une déconnexion du propriétaire arrête le démon et ses terminaux, sauf `prepare_handoff` ;
- ticket de handoff valable **120 s** ;
- observateurs possibles sans possession.

Requêtes : `ping`, `own`, `prepare_handoff`, `create_pty`, `create_pipe`, `list`, `get`, `wait`, `signal`, `set_metadata`, `write`, `resize`, `control`, `input`, `snapshot`, `read_rows`, `rename`, `replay`, `subscribe`, `terminate`, `shutdown`.

### Côté Core

- `persistent-pty.ts` : service ;
- `persistent-pty/daemon.ts` : client du démon (duplique `ProtocolVersion = 9` et `MaxFrameBytes = 8 * 1024 * 1024`) ;
- événements `persistent-pty.added/removed/updated` ;
- WebSocket `/api/experimental/persistent-pty/:id/connect` avec ticket, curseur, attachment et takeover.

### Handoff

Le handoff permet à un nouveau serveur de reprendre les terminaux d'un ancien sans les tuer :

1. l'ancien propriétaire appelle `prepare_handoff` ;
2. un ticket est émis (120 s) ;
3. le nouveau propriétaire s'authentifie et reprend ;
4. l'ancien se déconnecte sans arrêter le démon.

## 5. Shell selection

`packages/core/src/shell.ts` et `shell/select.ts` :

- liste les shells disponibles (`/api/shell`) ;
- choisit selon la config, l'OS et l'environnement ;
- expose les options (login, intéractif, arguments) ;
- un shell inconnu → `ShellNotFoundError`.

Sur Windows, le client Rust et la CLI interactive du démon PTY ne sont pas portés : utiliser directement le protocole 9 et `PipeConnection`.

## 6. Invariants

1. Un processus s'exécute dans l'Environment résolu, jamais implicitement sur l'hôte.
2. Un PTY simple meurt avec le serveur ; un PTY persistant survit.
3. Un démon PTY n'a qu'un propriétaire à la fois.
4. Une machine hors ligne reste listée ; ses opérations échouent explicitement.
5. Un ticket est à usage limité et expire.
6. Les bytes d'un terminal ne sont pas interprétés comme du texte par le serveur.

## 7. Fichiers de référence

- `packages/core/src/environment/*`, `environments.ts`.
- `packages/core/src/machine/*`, `pty/*`, `persistent-pty/*`, `shell/*`.
- `packages/process-daemon/` (Rust).
- `packages/protocol/src/groups/pty.ts`, `persistent-pty.ts`, `machine.ts`, `shell.ts`.
- `packages/schema/src/environment.ts`, `machine.ts`, `pty.ts`, `persistent-pty.ts`, `pty-ticket.ts`, `shell.ts`.

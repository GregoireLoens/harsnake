# CLI Rust et démon de processus

## 1. `packages/cli-rs`

Réécriture native de la CLI en Rust. Le binaire s'appelle **`opencode-native`** (version 0.1.0), publié comme préversion `cli-rs-v<version>` et **jamais** comme « Latest ».

### Crates (16)

`util`, `api-types`, `api`, `local`, `service`, `store`, `plugin-abi`, `ui`, `plugin`, `latex`, `mermaid`, `tui`, `mini`, `acp`, `drive`, `parity`, `cli`.

### Parité

- arbre de commandes statique dans `crates/cli/src/args.rs` ;
- parseur dans `parse.rs` ;
- `src/tests/tree.rs` compare l'arbre au dump TS ;
- `src/tests/output.rs` compare les sorties d'aide octet par octet ;
- fixtures dans `crates/cli/tests/fixtures/cli/help/`.

La surface est identique à `packages/cli`, avec les mêmes commandes, alias, paramètres et défauts.

### Différences

| Élément | TS | Rust |
| --- | --- | --- |
| nom racine | `opencode` | `opencode-native` (ou `OPENCODE_CLI_NAME`) |
| `--no-plugins` | non | oui |
| `upgrade --check` | non | oui |
| `plugin types [dir]` | non | oui (écrit `opencode-plugin.d.ts`, `psychoscript.d.ts`) |
| `plugin add/check` | oui | natif |
| `serve`, `uninstall` | oui | délégués à TS |
| `acp` | oui | natif |

### Délégation

`crates/service/src/delegate.rs` (`exec`/`forward`) cherche le binaire TS :

1. `OPENCODE_TS_BIN` ;
2. à côté du binaire ;
3. dans `PATH`.

`serve` et `uninstall` sont ainsi délégués au CLI TS.

### Résolution serveur

1. `--server` ;
2. standalone/`disabled` ;
3. première registration compatible prête ;
4. `ensure` en arrière-plan.

Rust ne stoppe jamais un service qu'il n'a pas démarré, sauf transfert vers un canal plus récent.

### Écarts assumés

Documentés dans `packages/cli-rs/parity/deviations/` :

- `D01-upgrade.md` ;
- `D01-no-plugins.md` ;
- `D01-plugin-add-tui-notice.md` ;
- autres écarts par fonctionnalité.

### Rôle actuel

`opencode-native` est une **préversion** : il ne remplace pas encore le CLI TS dans la distribution principale. Il sert à valider la parité et à préparer un binaire plus rapide.

## 2. `packages/process-daemon`

Démon PTY persistant `opencode-pty` (Rust 0.6.0, édition 2024), déplacé depuis `anomalyco/opencode-pty`.

### CLI

```text
opencode-pty daemon
opencode-pty play
opencode-pty status
opencode-pty stop
opencode-pty list
opencode-pty watch TERMINAL_ID
opencode-pty version | --version | -V
opencode-pty help | --help | -h
```

- toutes les commandes sauf `version`/`help` exigent `--name NAME` ;
- `--runtime-dir DIR` choisit `DIR/NAME` ;
- défaut : `${XDG_STATE_HOME:-~/.local/state}/opencode/pty` ;
- sockets : `/tmp/opencode-pty-<uid>/` (`OPENCODE_PTY_SOCKET_DIR`).

### Playground

`play` accepte : `new`, `list`, `use`, `run`, `send`, `screen`, `replay`, `resize`, `wait`, `kill`, `demo`, `help`, `quit|exit`.

### Protocole v9

- frames max **8 Mio** (`MAX_FRAME_BYTES`) ;
- requêtes : `ping`, `own`, `prepare_handoff`, `create_pty`, `create_pipe`, `list`, `get`, `wait`, `signal`, `set_metadata`, `write`, `resize`, `control`, `input`, `snapshot`, `read_rows`, `rename`, `replay`, `subscribe`, `terminate`, `shutdown` ;
- réponses : `owned`, `handoff`, `pong`, `created`, `process`, `processes`, `ok`, `exited`, `error`.

### Propriété

- un démon n'a **qu'un propriétaire** ;
- le serveur doit le revendiquer sous **5 s** par `own` authentifié ;
- une déconnexion du propriétaire arrête le démon et ses terminaux, sauf `prepare_handoff` ;
- ticket de handoff valable **120 s** ;
- les observateurs se connectent sans prendre possession.

### Plateformes

Sous Windows, le client Rust et la CLI interactive ne sont pas portés ; les intégrations doivent utiliser directement le protocole 9 et `PipeConnection`.

### Côté Core

`packages/core/src/persistent-pty/daemon.ts` duplique `ProtocolVersion = 9` et `MaxFrameBytes = 8 * 1024 * 1024`. Toute évolution du protocole doit être répercutée des deux côtés.

## 3. `packages/process-daemon` vs PTY simple

| Critère | PTY simple | Démon persistant |
| --- | --- | --- |
| survit au serveur | non | oui |
| survit au client | non | oui |
| propriétaire unique | non | oui |
| handoff | non | oui (120 s) |
| cas d'usage | terminal de session | terminal utilisateur durable |

## 4. Sécurité

1. Le socket Unix est protégé par les permissions du répertoire (`/tmp/opencode-pty-<uid>`).
2. `own` est authentifié ; un client non propriétaire ne peut pas écrire.
3. Un ticket de handoff est à usage limité et expire.
4. Le démon exécute des commandes avec les privilèges de l'utilisateur.
5. Un observateur peut lire le terminal : ne pas exposer un socket à d'autres utilisateurs.

## 5. Fichiers de référence

- `packages/cli-rs/` : `crates/cli/src/args.rs`, `parse.rs`, `crates/service/src/delegate.rs`, `parity/deviations/`, `docs/architecture.md`.
- `packages/process-daemon/` : `src/client.rs`, `README.md`, `Cargo.toml`.
- `packages/core/src/persistent-pty/daemon.ts`.
- `packages/core/src/persistent-pty/`.
- `.github/workflows/release-cli-rs.yml`.

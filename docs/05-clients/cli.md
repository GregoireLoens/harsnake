# CLI TypeScript

## 1. Rôle

`packages/cli` (`@opencode/cli`, 2.5.1) est la CLI de référence. Elle expose deux binaires :

- `opencode` → `bin/opencode.cjs` ;
- `opencode2` → `bin/opencode2.cjs` (shim vers le binaire natif éventuel).

Les wrappers Node résolvent un binaire de plateforme (AVX2, musl, baseline), relaient les signaux et lancent `src/index.ts` sous Bun.

## 2. Bootstrap

`packages/cli/src/index.ts` :

1. neutralise les proxies pour les requêtes locales (`NO_PROXY`/`no_proxy` + `127.0.0.1`, `localhost`, `::1`) ;
2. supprime `OSC7577_TOKEN` de l'environnement ;
3. `ensurePluginRuntime()` ;
4. traite `OPENCODE_SSH_ASKPASS_PORT` ;
5. construit la table de commandes avec des **handlers chargés paresseusement** ;
6. installe les gestionnaires de crash, heap/CPU profiling et deadline d'arrêt ;
7. exécute `Runtime.run(Commands, Handlers, …)`.

Le chargement paresseux est structurant : `opencode --help` ne charge ni serveur, ni TUI, ni providers.

## 3. Arbre des commandes

Racine : `opencode [directory]` avec :

- `--standalone`, `--server <url|host>`, `--auto`, `--continue/-c`, `--session/-s`, `--prompt/-p` ;
- flags cachés `--yolo`, `--dangerously-skip-permissions`.

| Commande | Options principales |
| --- | --- |
| `upgrade` (alias `update`) `[target]` | `--method/-m` : `curl`, `npm`, `pnpm`, `bun`, `yarn`, `vp`, `brew`, `winget` |
| `uninstall` | `--dry-run`, `--force/-f` |
| `acp` | `--login` |
| `api` `[operation \| method path]` | `--data/-d`, `--header/-H`, `--param` |
| `debug` | `agents`, `config`, `heap-dump --directory`, `paths [name]` |
| `auth` | `list --format`, `login [target] --method --answer`, `logout`, `export`, `import`, `switch` |
| `login` | alias caché de `auth login` |
| `mcp` | `list`, `add`, `auth`, `logout` |
| `plugin` | `list --builtin`, `add`, `check`, `update`, `remove` |
| `models` | server flags |
| `stats` | `--days`, `--year`, `--all`, `--project`, `--models`, `--tools`, `--cost`, `--full`, `--limit`, `--json` |
| `mini` | `--continue`, `--session`, `--fork`, `--replay`, `--replay-limit`, `--model`, `--agent`, `--prompt`, `--demo` |
| `run` | `[message...]`, `--continue`, `--session`, `--fork`, `--worktree`, `--model`, `--agent`, `--format`, `--file`, `--title`, `--archived`, `--thinking`, `--auto` |
| `session` | `list`, `delete`, `export`, `import` |
| `service` | `start`, `restart`, `status`, `stop`, `get`, `set`, `unset` |
| `reload` | server flags |
| `machine` | `add`, `list`, `remove`, `update` |
| `pair` | `--url`, `--remote`, `--yes/-y` |
| `serve` | `--hostname`, `--port`, `--cors`, `--service`, `--stdio` |

`--service` et `--stdio` sont mutuellement exclusifs. `debug paths` accepte `db`, `home`, `data`, `config`, `cache`, `state`, `tmp`, `bin`, `log`, `repos`.

## 4. Framework

`packages/cli/src/framework/` :

- `spec.ts` : description d'une commande (nom, args, flags, handler) ;
- `flag.ts` : flags typés et parsing ;
- `runtime.ts` : exécution Effect, gestion des erreurs, exit codes.

Chaque handler vit dans `src/commands/handlers/`. Les handlers peuvent être asynchrones et retourner un code de sortie.

## 5. Résolution du serveur

`packages/cli/src/services/server-connection.ts` applique l'ordre :

1. **`--server`** : URL/hôte fourni ; auth Basic `opencode` avec `OPENCODE_PASSWORD` ou credential local ; health check `/api/info` (5 s) ; avertissement si version différente.
2. **`--standalone`** ou `service.disabled: true` : serveur privé.
3. **`autostart: false`** (ex. `run`) : découverte d'un service existant, sinon serveur privé.
4. **Service managé** : découverte, démarrage ou remplacement selon la politique de version.

`--server` + `--standalone` échoue.

### Service managé

- fichiers `service.json`/`service-<canal>.json` ;
- port par défaut `0xC0DE` (49 374) ;
- mot de passe local ;
- processus détaché qui survit au terminal ;
- plusieurs clients peuvent s'y connecter.

### Serveur privé

`serve --stdio --port 0`, mot de passe par environnement, bail via stdin : EOF = arrêt. Utilisé par `run`, `acp`, tests.

## 6. `run`

`opencode run` est non interactif :

- accepte un message, des fichiers (`--file`, max 100, 10 Mio par pièce jointe) ;
- crée ou reprend une session ;
- streame les événements et affiche le résultat ;
- rejette automatiquement permissions et questions (sauf `--auto`/`--yolo`) ;
- `--format json` produit du JSON ligne par ligne ;
- `--worktree` crée un worktree ;
- `--thinking` affiche le raisonnement ;
- `--archived` inclut les sessions archivées.

Codes de sortie : 0 succès, 1 erreur, 130 SIGINT.

## 7. `serve`

Modes :

- `default` : serveur au premier plan ;
- `--service` : service managé ;
- `--stdio` : serveur privé avec pipe de readiness/bail.

Options : `--hostname` (défaut `127.0.0.1`), `--port` (0–65535), `--cors` (répétable).

## 8. `api`

`opencode api` permet d'appeler l'API sans curl :

```bash
opencode api session.list
opencode api GET /api/session
opencode api session.prompt --param sessionID=ses_... --data '{"...": "..."}'
```

- `--header/-H` (max 100) ;
- `--param` pour les paramètres de route ;
- `--data/-d` pour le corps JSON ;
- réutilise la résolution serveur standard.

C'est l'outil de debug recommandé pour vérifier un endpoint.

## 9. `auth`

- `list` : credentials disponibles (format table/json) ;
- `login [target]` : OAuth, clé ou commande ;
- `logout` ;
- `export`/`import` : transfert de credentials entre machines ;
- `switch` : change le credential actif.

Les credentials sont stockés dans la base (`credential`), jamais dans un fichier en clair.

## 10. `mcp` et `plugin`

- `mcp add` : serveur local ou distant, headers/env, portée globale ou projet ;
- `mcp auth`/`logout` : OAuth ;
- `plugin add` : package npm ou chemin ;
- `plugin list --builtin` : built-ins ;
- `plugin check`/`update` : mises à jour ;
- `plugin remove`.

## 11. `stats`

Agrège l'usage :

- par jour, année, projet, modèle, outil ;
- coût total ;
- `--full` pour toutes les colonnes ;
- `--json` pour l'automatisation.

## 12. `mini`

`opencode mini` lance le frontend terminal **mini** (distinct de la TUI Solid) :

- `--fork`, `--replay`, `--replay-limit` ;
- modèle/agent ;
- prompt initial ;
- `--demo` caché.

## 13. `service`

```bash
opencode service start
opencode service status
opencode service get password
opencode service set port 4097
opencode service stop
```

Clés : `disabled`, `remote`, `remoteAccepted`, `hostname`, `port`, `password`, `cors`, `env`.

## 14. `pair`

`opencode pair` génère un lien/QR d'appairage pour un client web/mobile :

- `--url` : URL du serveur ;
- `--remote` : appairage distant ;
- `--yes` : confirme.

Le code est à usage unique et expire.

## 15. Variables et chemins

| Variable | Effet |
| --- | --- |
| `OPENCODE_PASSWORD` | mot de passe client |
| `OPENCODE_SERVER_PASSWORD` | ancien nom |
| `OPENCODE_CLI_NAME` | nom racine affiché |
| `OPENCODE_TUI_CHANNEL` | canal de stockage TUI |
| `OPENCODE_FLAGS` | flags expérimentaux |
| `OPENCODE_TS_BIN` | binaire TS pour le CLI Rust |
| `OPENCODE_PTY_SOCKET_DIR` | sockets du démon PTY |

## 16. Tests et parité

- `packages/cli-rs` reproduit l'arbre et les sorties d'aide (fixtures) ;
- les tests CLI couvrent les commandes, les flags et la résolution serveur ;
- `dev:live` lance la TUI contre le service managé.

## 17. Fichiers de référence

- `packages/cli/src/index.ts`, `commands/commands.ts`, `commands/handlers/`, `framework/`, `services/`.
- `packages/cli/package.json`, `bin/opencode.cjs`.
- `packages/cli-rs/` (parité).

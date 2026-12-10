# Configuration

## 1. Deux couches à ne pas confondre

| Couche | Portée | Où | Exemple |
| --- | --- | --- | --- |
| **Configuration OpenCode** | serveur, sessions, providers, outils | `opencode.json`/`opencode.jsonc`, `.opencode/`, variables d'env | `model`, `permissions`, `mcp`, `providers` |
| **Configuration des clients** | apparence, keybinds, onglets, stockage local | `localStorage`, `state/<channel>/tui`, `config.json` de la CLI | thème, raccourcis, onglets ouverts |

Ce document traite la première. Les réglages locaux des clients sont décrits dans leurs chapitres respectifs.

## 2. Format

- JSON **ou JSONC** (commentaires et virgules finales acceptés) ;
- noms de fichiers : `opencode.json`, `opencode.jsonc` ;
- validation par `Config.Info` (Effect Schema), avec `onExcessProperty: "ignore"` pour tolérer les champs inconnus ;
- les champs obsolètes sont migrés par `ConfigNormalize.normalize` avec des diagnostics (`conflict`, `invalid`, `removed`, `unsupported`).

### Substitutions

| Syntaxe | Effet |
| --- | --- |
| `{env:VAR}` | remplace par la variable d'environnement (vide si absente) |
| `{file:./chemin}` | insère le contenu du fichier, échappé pour rester du JSON valide |

`{file:...}` est résolu relativement au fichier de config, avec `~/` supporté. Un fichier manquant substitue une chaîne vide et logue un avertissement : une référence obsolète ne doit pas empêcher le chargement de toutes les Locations. Les lignes commentées (`// {file:...}`) ne sont pas substituées.

## 3. Découverte

`packages/core/src/config/discovery.ts` énumère les sources dans l'ordre de priorité **croissante**.

### Répertoires

- **Système** : `/etc/opencode` (Linux), `/Library/Application Support/opencode` (macOS), `C:\ProgramData\opencode` (Windows).
- **Préférences managées macOS** : `/Library/Managed Preferences/ai.opencode.managed.plist`, puis la variante utilisateur.
- **Registre Windows** : `HKLM\SOFTWARE\Policies\opencode`, valeur `Config`.
- **Global** : répertoire de config OpenCode (`~/.config/opencode` ou équivalent XDG), plus `~/.claude` et `~/.agents`.
- **Projet** : marche depuis le répertoire de travail vers la racine, en examinant dans chaque dossier `.opencode/`, `.claude/`, `.agents/`, `opencode.jsonc`, `opencode.json`.
- **Overlay projet** : `~/.config/opencode/project/<projectID>/`, activé par le flag `project_overlay`.
- **Explicite** : `--config <fichier>`.
- **Contenu inline** : `OPENCODE_CONFIG_CONTENT`.

### Ordre de fusion

Du plus bas au plus haut :

1. **policies managées** (documents réduits aux `policies`, ordre inversé) ;
2. **documents d'intégration** (connexions OAuth/console) ;
3. **documents `.well-known`** ;
4. **global supplémentaire** (répertoires du dossier global) ;
5. **fichier explicite** ;
6. **fichiers directs** trouvés dans la marche projet (`opencode.json[c]`) ;
7. **répertoires projet `.opencode/`** ;
8. **overlay projet** ;
9. **`OPENCODE_CONFIG_CONTENT`** ;
10. **réglages managés** (système, préférences macOS, registre Windows).

Les **policies** suivent une règle distincte : elles sont évaluées dans l'ordre inverse de chargement, et les policies managées sont chargées en premier pour conserver l'autorité finale des fichiers.

`Config.latest(entries, key)` renvoie la **dernière** entrée qui définit la clé : c'est la valeur effective.

## 4. Champs de `Config.Info`

| Champ | Type | Rôle |
| --- | --- | --- |
| `$schema` | string | référence JSON Schema |
| `shell` | string | shell par défaut (terminal et outil `shell`) |
| `model` | sélection | modèle par défaut |
| `default_agent` | string | agent primaire par défaut (`build`) |
| `update` | `disable\|notify\|auto` | politique de mise à jour |
| `share` | `manual\|auto\|disabled` | partage de session (surface historique) |
| `enterprise.url` | string | service de partage d'entreprise |
| `username` | string | nom affiché et identité de télémétrie |
| `timezone` | IANA | fuseau des schedules |
| `automations` | bool | active les automatisations (défaut `true`) |
| `permissions` | `Permission.Ruleset` | règles d'outils ordonnées |
| `policies` | `ConfigPolicy.Info[]` | accès providers/outils/intégrations |
| `agents` | record | agents intégrés surchargés ou personnalisés |
| `commands` | record | commandes slash |
| `snapshots` | bool | snapshots pour undo/revert |
| `watcher` | objet | surveillance de fichiers |
| `formatter` | objet | formatters (Prettier/Biome/built-ins) |
| `lsp` | objet | serveurs de langage (config uniquement, pas de runtime LSP dans Core) |
| `media` | objet | traitement média |
| `tool_output` | objet | seuils de troncature |
| `mcp` | objet | serveurs MCP |
| `compaction` | objet | comportement de compaction |
| `skills` | string[] | chemins/URL supplémentaires de skills |
| `instructions` | string[] | instructions ambiantes |
| `references` | objet | répertoires locaux ou dépôts Git |
| `websearch` | sélection | provider de recherche web |
| `plugins` | directives | activation/déclaration de plugins |
| `worktree` | objet | défauts de création de worktree |
| `warming` | objet | sessions maintenues chaudes (défaut `false`) |
| `providers` | record | providers et modèles |
| `identities` | record | fournisseurs d'identité (flag `identities`) |
| `experimental` | objet | flags expérimentaux |

### Exemple minimal

```jsonc
{
  "$schema": "https://opencode.ai/config.json",
  "model": "anthropic/claude-sonnet-4-5",
  "default_agent": "build",
  "permissions": [
    { "action": "edit", "resource": "src/**", "effect": "allow" },
    { "action": "shell", "resource": "*", "effect": "ask" }
  ],
  "mcp": {
    "docs": { "type": "remote", "url": "https://example.com/mcp" }
  }
}
```

### Migration V1

`ConfigNormalize.normalize` migre notamment :

- `snapshot` → `snapshots` ;
- `autoupdate` → `update` (`true` → `auto`, `"notify"` → `notify`, `false` → `disable`) ;
- `autoshare` → `share` ;
- `attachment` → `media` ;
- `reference` → `references` ;
- `command` → `commands` ;
- les anciens agents/commands/MCP/providers/permissions/plugins V1.

Les clés de premier niveau supprimées (`logLevel`, `server`, `subagent_depth`, `layout`) produisent un diagnostic `unsupported`.

## 5. Rechargement

`Config` est un service **State.Transformable** :

- un watcher surveille les racines de config et les fichiers référencés par `{file:...}` ;
- un changement pertinent déclenche un reload (debounce) ;
- les documents sont rechargés, renormalisés et fusionnés ;
- si le résultat diffère, `config.updated` est publié ;
- les plugins de config (`ConfigPluginSource`) peuvent appliquer des opérations (`set`, `remove`, `merge`) sur l'état ;
- les services dépendants (providers, agents, commands, MCP, skills) observent l'événement et se recomposent.

Le rechargement est **atomique du point de vue des lecteurs** : un handler qui tient une référence à l'état courant continue de l'utiliser jusqu'à la prochaine lecture.

## 6. Flags expérimentaux

`packages/core/src/flag.ts` et `flag/resolve.ts` résolvent un flag par priorité :

1. `OPENCODE_FLAGS` : liste séparée par virgules ; `-clé` désactive, `all` active tout ;
2. `experimental.<clé>` du document de config de plus haute priorité ;
3. `experimental.all_flags: true` ;
4. défauts par canal : `local` et `dev` activent certains flags par défaut, les canaux de release non.

L'état expose `{ enabled, source: "env" | "config" | "default" }`. `GET /api/experimental/flag` permet aux clients de connaître les flags actifs ; les outils et plugins les consultent via `Flag.Service`.

Exemples de flags structurants : `identities`, `env_secrets`, `mcp_apps`, `artifacts`, `full_codemode`, `project_overlay`, `persistent_pty`, `browser`.

## 7. Configuration du service local

La CLI et les clients partagent un fichier de service :

| Chemin | Usage |
| --- | --- |
| `~/.local/state/opencode/service.json` | canaux `latest`, `dev`, `beta`, `next` |
| `~/.local/state/opencode/service-<canal>.json` | autres canaux |

Clés : `disabled`, `remote`, `remoteAccepted`, `hostname`, `port`, `password`, `cors`, `env`.

- port par défaut : `0xC0DE` (49 374) pour les quatre canaux standards, `0xC0DF` pour `local`, sinon `10000 + hash(canal) % 50000` ;
- sous Windows, les ports ≥ `0x8000` sont ramenés dans `0x7000 | (port & 0xfff)` ;
- le mot de passe est un secret local ; il n'est jamais transmis au renderer desktop.

Commandes : `opencode service get|set|unset|start|restart|status|stop`.

## 8. Répertoires de données

| Variable / chemin | Contenu |
| --- | --- |
| `XDG_CONFIG_HOME/opencode` | configuration globale |
| `XDG_DATA_HOME/opencode` | base SQLite, blobs, artefacts, tool-output |
| `XDG_STATE_HOME/opencode` | état local, service.json, TUI, logs |
| `XDG_CACHE_HOME/opencode` | caches (repos, ripgrep, médias) |
| `OPENCODE_CONFIG_CONTENT` | config inline (tests, embedders) |
| `OPENCODE_CONFIG` | fichier explicite (équivalent `--config`) |
| `OPENCODE_DB` | chemin de base alternatif |
| `OPENCODE_PASSWORD` | mot de passe du serveur (client) |
| `OPENCODE_SERVER_PASSWORD` | ancien nom, encore accepté |
| `OPENCODE_FLAGS` | flags expérimentaux |
| `OPENCODE_CHANNEL` | canal (`local`, `dev`, `beta`, `latest`, `next`) |

## 9. Identités et secrets

- `identities` déclare des fournisseurs d'identité qui produisent un token injecté dans les headers via `{identity:<id>}`.
- `env_secrets` (flag) permet à un outil de demander un secret write-only ; il n'est jamais renvoyé au modèle.
- Les credentials OAuth sont stockés dans la table `credential`, pas dans la config.
- Les secrets de config ne doivent pas être commités ; préférer `{env:...}`, `{file:...}` ou les credentials.

## 10. Bonnes pratiques

1. **Une config par responsabilité** : projet dans `.opencode/`, préférences utilisateur dans le global.
2. **Ne pas dupliquer** : une policy managée doit rester la seule source d'une règle d'entreprise.
3. **Utiliser `{env:...}`** pour les secrets et `{file:...}` pour les gros blocs réutilisables.
4. **Valider** : les erreurs de schéma sont visibles dans les logs et via `GET /api/config`.
5. **Tester le rechargement** : un changement de config doit être observable sans redémarrage.

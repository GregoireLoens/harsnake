# Stockage SQLite

## 1. Une base par serveur

OpenCode utilise **SQLite** comme unique base de données, via `effect/sql` + Drizzle. Il n'y a pas de PostgreSQL, Redis ou base externe : un serveur possède un fichier, les clients n'y accèdent jamais directement.

| Contexte | Emplacement |
| --- | --- |
| Utilisateur | `$XDG_DATA_HOME/opencode/opencode.db` (ou équivalent) |
| Chemin explicite | `OPENCODE_DB`, option `database.path` du SDK |
| Tests / embedder | `:memory:` |
| Workerd | SQLite du Durable Object (`DurableObjectStorage`) |

La base est ouverte avec un **verrou par chemin** (`Semaphore`) pour éviter que deux instances compilent le schéma en parallèle. Le fichier est restreint au propriétaire (`chmod 600`) à la création.

## 2. Pragmas

Hors Workerd (qui refuse les pragmas de tuning) :

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
PRAGMA cache_size = -64000;   -- 64 Mio
PRAGMA foreign_keys = ON;
```

- **WAL** : lectures concurrentes pendant une écriture ; adapté à un serveur mono-processus avec plusieurs Locations.
- **busy_timeout** : 5 s avant `SQLITE_BUSY` ; au-delà, l'écriture est perdue et une erreur de stockage est remontée.
- **foreign_keys** : les suppressions en cascade sont réelles (session → messages → parties).

## 3. Migrations

`packages/core/src/database/migration/` contient **76 migrations** horodatées (`20260127222353_...`). Elles sont appliquées :

1. dans l'ordre ;
2. dans une transaction ;
3. avec `PRAGMA defer_foreign_keys = ON` (ou `foreign_keys = OFF` selon le runtime) pour les reconstructions de table ;
4. une seule fois par base (table de suivi Drizzle).

La migration V1 (`v1-migration.ts`) importe une base historique si elle existe ; elle n'est exécutée que pour un fichier utilisateur ouvert explicitement, jamais pour `:memory:` ni une base injectée (les embedders ne doivent pas hériter des credentials de l'utilisateur).

## 4. Tables

### Sessions et conversation

| Table | Rôle | Clés / index |
| --- | --- | --- |
| `session_v2` | état projeté de la session | PK `id`, FK `project_id` cascade, index projet/workspace/parent |
| `session_message` | messages | PK `id`, unique `(session_id, seq)`, index type/temps |
| `session_part` | parties d'un message (texte, raisonnement, outil, fichier…) | PK `(message_id, ordinal)`, FK cascade |
| `session_inbox` | file durable des prompts | PK `id`, unique `(session_id, enqueued_seq)`, index delivery |
| `instruction_entry` | instructions projet par session | PK `(session_id, key)` |
| `instruction_blob` | contenu d'instruction content-addressed | PK `hash` |
| `instruction_state` | epoch et watermark des instructions | PK `session_id` |

Colonnes notables de `session_v2` :

- `directory`, `path`, `workspace_id`, `parent_id`, `fork_session_id`, `fork_boundary` ;
- `title`, `slug`, `version`, `share_url` (héritage) ;
- `metadata`, `revert`, `permission`, `agent`, `model` ;
- compteurs `cost`, `tokens_*`, `summary_*` ;
- `time_created`, `time_updated`, `time_busy`, `time_idle`, `time_viewed`, `time_compacting`, `time_archived` ;
- **`time_suspended`** : timestamp du claim d'exécution (nom historique) ;
- `resume_attempts` : compteur de reprises après crash.

`time_suspended` non nul sans terminal = session à reprendre au démarrage.

### Événements

| Table | Rôle |
| --- | --- |
| `event` | payloads durables (`id`, `aggregate_id`, `seq`, `created`, `type`, `data`) |
| `event_sequence` | curseur par agrégat (`aggregate_id`, `seq`, `owner_id`) |

`event_sequence` existe même quand la persistance des payloads est désactivée (`persist: false`) : il porte l'ordre et l'ownership.

### Projets, workspaces, worktrees

| Table | Rôle |
| --- | --- |
| `project` | projet (racine, identité, icône) |
| `project_directory` | répertoires rattachés à un projet |
| `workspace` | workspace (connexion, statut) |
| `worktree` | worktree Git (branche, chemin, statut) |
| `space` | espaces (regroupements de sessions) |

### Outils et exécution

| Table | Rôle |
| --- | --- |
| `job` | jobs durables (`shell`, `subagent`, `image`, `video`, `codemode`) |
| `permission` | demandes de permission en attente et historique |
| `codemode_repl_session` | sessions REPL chaudes |
| `codemode_repl_blob` | blobs produits par un script |
| `codemode_repl_blob_ref` | références vers ces blobs |

### Médias et artefacts

| Table | Rôle |
| --- | --- |
| `blob_v2` | contenu content-addressed (SHA-256), lecture seule |
| `blob_ref_v2` | références (session, message, artefact) vers un blob |
| `blob` / `blob_ref` | ancien stockage, conservé pour la compatibilité |
| `artifact` | artefacts versionnés et leurs métadonnées |

Les octets vivent hors base : `<data>/blobs/<hash>` et `<data>/artifacts/<id>`. La base ne stocke que métadonnées et références. `release` ne supprime un blob que lorsque plus aucune référence ne le pointe.

### Configuration et identités

| Table | Rôle |
| --- | --- |
| `credential` | credentials OAuth (`integration_id`, `label`, tokens) |
| `env_secret` | secrets d'environnement write-only |
| `account`, `account_state`, `control_account` | comptes et état actif (legacy) |
| `kv` | clé-valeur interne (caches, invitations, flags) |
| `machine` | machines appairées (`id`, `key`, unique `machine_key_idx`) |

Le KV est utilisé pour :

- les listes d'outils MCP (`mcp/tools/<hash>`, TTL 30 jours) ;
- les invitations machine (`machine.invite:<id>`, TTL 5 minutes) ;
- divers caches avec TTL.

### Automatisations

| Table | Rôle |
| --- | --- |
| `automation` | trigger (`At`, `Every`, `Cron`, `Event`), action (`Prompt`, `Code`, `Shell`), statut |

## 5. Patterns d'écriture

### Transactions

Les opérations qui touchent plusieurs tables utilisent `db.transaction(...)` :

- publication d'un événement durable + projection + mise à jour de séquence ;
- création d'une session + inbox initiale ;
- livraison d'un message + mise à jour de l'inbox ;
- fin d'un job + libération du claim.

Le bus impose que le **projecteur s'exécute dans la transaction** : si le projecteur échoue, l'événement n'est pas publié.

### Idempotence

- les IDs sont générés avant l'écriture et brandés ;
- `session_message` a un index unique `(session_id, seq)` ;
- `session_inbox` a un index unique `(session_id, enqueued_seq)` ;
- le replay d'événement vérifie l'identité de la ligne existante.

### Batching

`database/batch.ts` regroupe certaines écritures (parties de streaming, deltas) pour éviter une transaction par token. Les deltas restent ordonnés ; la projection finale fait foi.

## 6. Workerd

Sur Cloudflare, la base est fournie par `DurableObjectStorage` :

- pas de pragmas de tuning ; `foreign_keys` est appliqué par la plateforme ;
- les transactions sont gérées nativement (`managesTransactionsNatively`) ;
- `defer_foreign_keys` doit être activé **dans** la transaction ;
- les blobs et artefacts ne sont pas supportés (pas de disque) ;
- `events.persist: true` est le défaut pour permettre le replay.

## 7. Sauvegarde et réparation

- **Sauvegarde** : copier le fichier + `-wal` + `-shm` à froid, ou utiliser `sqlite3 .backup`.
- **Cohérence** : `PRAGMA integrity_check` en cas de doute.
- **Réparation** : les projections peuvent être reconstruites depuis le journal si `persist: true` ; sans payloads, seules les projections subsistent.
- **Suppression** : supprimer la base efface sessions, credentials, blobs et jobs. Les fichiers de `<data>/blobs` et `<data>/artifacts` doivent être supprimés séparément.
- **Migration** : une migration échouée annule sa transaction ; la base reste à la version précédente.

## 8. Requêtes et accès

- Aucun client ne parle SQLite directement : tout passe par l'API HTTP ou le SDK.
- Les handlers utilisent les services (`SessionStore`, `Project`, `Worktree`…) qui encapsulent Drizzle.
- Les requêtes de recherche de sessions utilisent un index dédié (`SessionSearchBuild`) et non des `LIKE` sur toute la table.
- Les listes sont paginées par curseur (`after`, `limit`) plutôt que par offset quand le volume peut être grand.

## 9. Limites connues

- SQLite ne supporte qu'un écrivain à la fois : les écritures concurrentes attendent `busy_timeout`.
- Un seul serveur doit posséder une base donnée ; le claim de session n'est pas un verrou distribué.
- La taille de la base croît avec l'historique des événements si `persist: true` ; la rétention des jobs est limitée (`COMPLETED_LIMIT = 25`).
- Les blobs ne sont pas dédupliqués entre bases.
- Workerd impose des contraintes (pas de disque, pas de pragmas) qui changent le comportement de certains services.

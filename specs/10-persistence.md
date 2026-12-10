# 10 — Persistance

## 1. Principe

SQLite est la source de vérité. Les fichiers (tool outputs, blobs) sont des objets adressés par chemin ou hash, référencés par la base.

- Une base par process/utilisateur : `$XDG_DATA_HOME/harsnake/harsnake.db`.
- Possibilité de `--db <path>` ou `HARSNAKE_DB`.
- `:memory:` pour les tests.
- WAL, `synchronous=NORMAL`, `busy_timeout=5000`, `foreign_keys=ON`.
- Une seule instance d'écriture par base (pas de multi-process).

## 2. Tables Core réutilisées

Harsnake utilise les tables du Core pour les sessions et les événements. Il ne les modifie pas directement : il passe par les services Core.

| Table | Contenu |
| --- | --- |
| `session_v2` | session, modèle, agent, location, usage, claim |
| `session_message` | messages |
| `session_part` | parties de message |
| `session_inbox` | prompts admis |
| `event` | événements durables |
| `event_sequence` | curseur par agrégat |
| `permission` | demandes/approbations |
| `job` | jobs (sous-agents, shell long) |
| `kv` | caches internes |
| `blob_v2` / `blob_ref_v2` | médias |
| `project` | projet Core (créé automatiquement) |

> Les noms exacts et colonnes sont ceux de Core 2.5.1. Toute migration Core doit être suivie d'un test de compatibilité Harsnake.

## 3. Tables Harsnake

Préfixe `har_` pour éviter les collisions et rendre la propriété claire.

### 3.1 `har_migration`

```sql
CREATE TABLE har_migration (
  id TEXT PRIMARY KEY,
  applied_at INTEGER NOT NULL
);
```

### 3.2 `har_session_attachment`

Lie une session ACP à son contexte client.

```sql
CREATE TABLE har_session_attachment (
  session_id TEXT PRIMARY KEY REFERENCES session_v2(id) ON DELETE CASCADE,
  cwd TEXT NOT NULL,
  additional_directories TEXT NOT NULL DEFAULT '[]',
  mcp_servers TEXT NOT NULL DEFAULT '[]',
  client_capabilities TEXT NOT NULL DEFAULT '{}',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
```

- `additional_directories` : JSON array de chemins.
- `mcp_servers` : JSON array de définitions ACP.
- `client_capabilities` : JSON (fs, terminal, elicitation).

### 3.3 `har_tool_output`

```sql
CREATE TABLE har_tool_output (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES session_v2(id) ON DELETE CASCADE,
  message_id TEXT,
  call_id TEXT,
  path TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  lines INTEGER,
  created_at INTEGER NOT NULL,
  expires_at INTEGER
);

CREATE INDEX har_tool_output_session_idx ON har_tool_output(session_id);
CREATE INDEX har_tool_output_expires_idx ON har_tool_output(expires_at);
```

- `path` : chemin absolu dans `<data>/tool-output/`.
- `bytes` : taille réelle.
- `expires_at` : rétention.

### 3.4 `har_token_ledger`

```sql
CREATE TABLE har_token_ledger (
  id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES session_v2(id) ON DELETE CASCADE,
  message_id TEXT,
  step INTEGER NOT NULL,
  model TEXT NOT NULL,
  estimated INTEGER NOT NULL DEFAULT 1,
  sections TEXT NOT NULL,
  input INTEGER NOT NULL,
  output INTEGER NOT NULL,
  cache_read INTEGER NOT NULL DEFAULT 0,
  cache_write INTEGER NOT NULL DEFAULT 0,
  total INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE INDEX har_token_ledger_session_idx ON har_token_ledger(session_id, step);
```

### 3.5 `har_approval`

Approbations `always` Harsnake, si on ne réutilise pas `permission` Core.

```sql
CREATE TABLE har_approval (
  id TEXT PRIMARY KEY,
  action TEXT NOT NULL,
  resource TEXT NOT NULL,
  version TEXT,
  scope TEXT NOT NULL DEFAULT 'global',
  created_at INTEGER NOT NULL,
  expires_at INTEGER
);

CREATE UNIQUE INDEX har_approval_key_idx ON har_approval(action, resource, scope);
```

### 3.6 `har_mcp_server`

Cache des serveurs MCP par session (si non stocké dans l'attachment).

```sql
CREATE TABLE har_mcp_server (
  session_id TEXT NOT NULL REFERENCES session_v2(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  config TEXT NOT NULL,
  status TEXT NOT NULL,
  last_error TEXT,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (session_id, name)
);
```

### 3.7 `har_schema_version`

```sql
CREATE TABLE har_schema_version (
  version INTEGER PRIMARY KEY,
  applied_at INTEGER NOT NULL
);
```

## 4. Événements et projections

### 4.1 Écriture

- Un événement durable est écrit dans `event` avec `seq` par agrégat.
- Les projections (`session_v2`, `session_message`, `session_part`, `session_inbox`) sont écrites dans la même transaction.
- Si une projection échoue, l'événement n'est pas publié.

### 4.2 Replay

- `event` conserve le payload si `persist: true`.
- `event_sequence` conserve le curseur même sans payload.
- Le replay vérifie l'identité de l'événement.
- Un événement rejoué avec un payload différent est un defect.

### 4.3 Rétention

- événements : 30 jours ou 1 Gio ;
- tool outputs : 7 jours ou 1 Gio ;
- blobs : supprimés quand plus référencés ;
- sessions : pas de rétention par défaut ;
- logs : 7 jours.

## 5. Migrations

### 5.1 Ordre

1. migrations Core (Drizzle) ;
2. migrations Harsnake (`har_*`) ;
3. vérification de version ;
4. ouverture normale.

### 5.2 Règles

- une migration est idempotente ;
- une migration échoue dans une transaction ;
- pas de migration destructive sans sauvegarde ;
- une version inconnue → refus de démarrer, message clair.

### 5.3Compatibilité Core

- Harsnake épingle une version de Core.
- Un upgrade Core peut changer `session_v2` ; lancer les tests de migration.
- Ne pas lire les tables Core directement dans le code Harsnake si un service existe.

## 6. Fichiers

### 6.1 Arborescence

```text
$XDG_DATA_HOME/harsnake/
  harsnake.db
  harsnake.db-wal
  harsnake.db-shm
  tool-output/
    tool_<id>
  blobs/
    <hash>
  logs/
    harsnake.log
```

### 6.2 Tool outputs

- nom : `tool_<ulid>`;
- contenu brut ;
- index dans `har_tool_output` ;
- suppression à l'expiration ;
- pas de contenu dans la base.

### 6.3 Blobs

- content-addressed (SHA-256) ;
- nom : hash ;
- référence via `blob_ref_v2` ;
- suppression quand plus référencé.

## 7. Transactions

### 7.1 Admission

```text
BEGIN
  insert session_inbox
  insert event (session.inbox.enqueued)
  update event_sequence
COMMIT
```

### 7.2 Step

```text
BEGIN
  update session_part
  insert event (text.delta/ended)
  update event_sequence
COMMIT
```

### 7.3 Claim

```text
BEGIN
  update session_v2 set time_suspended = now
  insert event (session.execution.started)
  update event_sequence
COMMIT
```

### 7.4 Terminal

```text
BEGIN
  update session_v2 set time_suspended = null
  insert event (session.execution.succeeded)
  update event_sequence
COMMIT
```

## 8. Concurrence

- Un seul writer : SQLite.
- `busy_timeout` 5 s.
- Les lectures peuvent être concurrentes (WAL).
- Une transaction longue bloque les écritures : garder les transactions courtes.
- Les tool outputs sont écrits **avant** la transaction, puis référencés.

## 9. Sauvegarde

```bash
sqlite3 harsnake.db ".backup harsnake.backup.db"
```

- sauvegarder aussi `tool-output/` et `blobs/` si on veut les références ;
- une base seule reste cohérente, mais les tool outputs manquants sont des références mortes ;
- tester la restauration.

## 10. Réparation

- `PRAGMA integrity_check` ;
- reconstruire les projections depuis `event` si `persist: true` ;
- supprimer les tool outputs orphelins ;
- supprimer les blobs non référencés ;
- ne jamais éditer `session_v2` à la main sans comprendre le claim.

## 11. Critères d'acceptation

1. Une base `:memory:` fonctionne pour les tests.
2. Un crash pendant une transaction ne corrompt pas la base.
3. Un événement et sa projection sont atomiques.
4. Un tool output expiré est supprimé.
5. Un blob non référencé est supprimé.
6. Une migration échouée laisse la base intacte.
7. Un upgrade Core est testé.
8. Une sauvegarde se restaure.
9. Aucun secret dans les tables.
10. Le ledger est requêtable par session.

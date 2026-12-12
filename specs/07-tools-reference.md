# 07 — Référence des outils

> MVP : `read`, `write`, `edit`, `glob`, `grep`, `shell`, `task`, `skill`, `mcp`.
> Tous les outils sont désactivables par agent/config.

## 1. `read`

### Rôle

Lire un fichier texte, un répertoire, une image ou un PDF.

### Input

```ts
{
  path: string          // absolu ou relatif au cwd
  offset?: number       // ligne de départ, 1-based
  limit?: number        // max de lignes/entrées, défaut 200, max 2000
}
```

### Output

```ts
{
  type: "text" | "directory" | "image" | "pdf"
  path: string
  content?: string      // texte avec numéros de ligne
  entries?: string[]    // répertoire
  next?: number         // offset suivant
  truncated?: boolean
  mime?: string
}
```

### Comportement

- résout le chemin, vérifie la permission `read` ;
- si répertoire : liste triée, une entrée par ligne, ignorés filtrés ;
- si texte : détecte l'encodage, refuse le binaire, préfixe les lignes `N: ` ;
- si image/PDF : attache si le modèle le supporte, sinon retourne le chemin ;
- plafonne à `limit` lignes et `MAX_READ_BYTES` (256 Kio) ;
- `next` permet la pagination.

### Erreurs

`NOT_FOUND`, `PERMISSION_DENIED`, `IS_DIRECTORY`, `BINARY`, `TOO_LARGE`.

### Token budget

- max 200 lignes par défaut ;
- max 256 Kio ;
- pas de fichier entier si `next` est présent.

## 2. `write`

### Rôle

Créer un fichier ou remplacer son contenu.

### Input

```ts
{
  path: string
  content: string
  createParents?: boolean // défaut false
}
```

### Output

```ts
{ path: string; bytes: number; created: boolean }
```

### Comportement

- permission `edit` ;
- refuse d'écraser un fichier non lu dans la session (sauf `force`, non exposé au modèle) ;
- crée les parents si demandé ;
- écrit atomiquement (temp + rename) ;
- applique le formatter si configuré ;
- capture un snapshot avant écriture ;
- retourne un diff court.

### Erreurs

`PERMISSION_DENIED`, `IS_DIRECTORY`, `NOT_FOUND`, `IO_ERROR`, `TOO_LARGE`.

## 3. `edit`

### Rôle

Remplacer une chaîne exacte dans un fichier.

### Input

```ts
{
  path: string
  oldString: string
  newString: string
  replaceAll?: boolean // défaut false
}
```

### Output

```ts
{ path: string; replacements: number; diff: string }
```

### Comportement

- permission `edit` ;
- `oldString` doit apparaître exactement une fois si `replaceAll` est faux ;
- `oldString` et `newString` doivent différer ;
- gère CRLF/LF sans changer le style du fichier ;
- écrit atomiquement ;
- snapshot avant ;
- formatter après ;
- retourne un diff compact.

### Erreurs

`NOT_UNIQUE`, `NOT_FOUND`, `NO_CHANGE`, `PERMISSION_DENIED`, `IO_ERROR`.

### Token budget

- diff limité à 4 000 caractères ;
- le fichier complet n'est jamais renvoyé.

## 4. `glob`

### Rôle

Lister des fichiers par motif.

### Input

```ts
{
  pattern: string       // "**/*.ts"
  path?: string         // racine, défaut cwd
  limit?: number        // défaut 200, max 1000
}
```

### Output

```ts
{ files: string[]; truncated: boolean }
```

### Comportement

- permission `read` ;
- ignore `.git`, `node_modules`, `.venv`, `dist`, `build` par défaut ;
- tri stable (chemin) ;
- retourne des chemins relatifs au cwd ;
- pas de contenu.

### Erreurs

`INVALID_PATTERN`, `PERMISSION_DENIED`, `NOT_FOUND`.

## 5. `grep`

### Rôle

Rechercher une expression dans les fichiers.

### Input

```ts
{
  pattern: string
  path?: string
  include?: string      // glob, ex. "*.ts"
  caseSensitive?: boolean // défaut true
  fixed?: boolean       // littéral au lieu de regex
  context?: number      // lignes avant/après, défaut 0, max 3
  limit?: number        // défaut 50, max 200
}
```

### Output

```ts
{
  matches: Array<{
    path: string
    line: number
    column: number
    text: string
    context?: string[]
  }>
  truncated: boolean
}
```

### Comportement

- permission `read` ;
- utilise ripgrep si disponible, sinon fallback JS ;
- refuse les motifs dangereux (catastrophic backtracking) ;
- ignore les binaires ;
- tronque les lignes à 2 000 caractères ;
- retourne au max `limit` matches.

### Erreurs

`INVALID_PATTERN`, `PERMISSION_DENIED`, `TIMEOUT`.

## 6. `shell`

### Rôle

Exécuter une commande shell et retourner sa sortie.

### Input

```ts
{
  command: string
  cwd?: string
  timeoutMs?: number    // défaut 120000, max 600000
  background?: boolean  // défaut false
  description?: string  // explication courte
}
```

### Output

```ts
{
  exitCode: number | null
  signal?: string
  stdout: string
  stderr: string
  outputPath?: string   // sortie complète si tronquée
  durationMs: number
  background?: boolean
}
```

### Comportement

- permission `shell` (ressource = commande) ;
- exécute dans `cwd` (ou cwd session) ;
- **mode client** (`terminal: true`, défaut Paseo) :
  - `terminal/create` avec commande, cwd, env ;
  - `terminal/wait_for_exit` ;
  - `terminal/output` pour stdout/stderr ;
  - `terminal/kill` sur timeout/annulation ;
  - `terminal/release` dans tous les cas ;
- **mode local** (fallback) : `$SHELL -lc` sur Unix, `cmd /c` ou PowerShell sur Windows ;
- timeout : tue le terminal/processus ;
- `background` : non supporté via ACP au MVP ; `UNSUPPORTED` ou fallback local explicite ;
- stdout/stderr fusionnés ou séparés ;
- tronque à 8 000 caractères, stocke le reste ;
- pas de PTY persistant ;
- pas de process-daemon.

### Erreurs

`PERMISSION_DENIED`, `TIMEOUT`, `SPAWN_FAILED`, `CANCELLED`, `OUTPUT_TOO_LARGE`.

### Sécurité

- la commande est visible dans la permission ;
- pas de shell imbriqué inutile ;
- les secrets d'environnement ne sont pas injectés par défaut ;
- les variables sensibles sont filtrées.

## 7. `task`

### Rôle

Déléguer une tâche à un sous-agent.

### Input

```ts
{
  description: string
  prompt: string
  agent?: "explore" | "general" | string
  model?: string        // provider/model#variant
  background?: boolean  // défaut false
}
```

### Output

```ts
{
  sessionID: string
  status: "completed" | "failed" | "cancelled" | "running"
  summary: string
  usage?: Usage
}
```

### Comportement

- permission `task` ;
- crée une session enfant (`parentID`) ;
- agent par défaut `explore` ;
- budget tokens/max steps ;
- si `background`, retourne immédiatement et injecte le résultat plus tard ;
- sinon attend et retourne un résumé ;
- profondeur max 2 ;
- pas de `question` dans l'enfant.

### Erreurs

`PERMISSION_DENIED`, `AGENT_NOT_FOUND`, `DEPTH_EXCEEDED`, `BUDGET_EXCEEDED`, `CANCELLED`.

### Token budget

- résumé max 2 000 caractères ;
- l'historique complet reste dans la session enfant.

## 8. `skill`

### Rôle

Charger le contenu d'une skill.

### Input

```ts
{ id: string; args?: string }
```

### Output

```ts
{
  id: string
  name: string
  content: string
  files?: string[]
}
```

### Comportement

- permission `skill` ;
- résout la skill (dossier, URL, MCP) ;
- charge `SKILL.md` à la demande ;
- limite le contenu à 16 Kio ;
- liste les fichiers annexes sans les charger ;
- injecte le contenu dans le contexte du step suivant.

### Erreurs

`NOT_FOUND`, `PERMISSION_DENIED`, `LOAD_FAILED`.

## 9. `mcp`

### Rôle

Passerelle unique vers les outils MCP, pour éviter d'injecter tous les schémas.

### Input

```ts
{
  action: "list" | "describe" | "call"
  server?: string
  tool?: string
  input?: Record<string, unknown>
}
```

### Output

```ts
{
  servers?: Array<{ name: string; status: string; tools: number }>
  tools?: Array<{ name: string; description: string }>
  schema?: Record<string, unknown>
  result?: unknown
}
```

### Comportement

- permission `mcp` (ressource = serveur/outil) ;
- `list` : noms + descriptions courtes ;
- `describe` : schéma d'un outil ;
- `call` : exécute l'outil MCP ;
- les outils MCP ne sont jamais tous injectés dans le prompt initial ;
- timeout 60 s ;
- résultat borné ;
- erreur MCP = résultat d'erreur.

### Erreurs

`MCP_NOT_FOUND`, `MCP_TOOL_NOT_FOUND`, `MCP_TIMEOUT`, `MCP_ERROR`, `PERMISSION_DENIED`.

## 10. Outils désactivés par défaut

`webfetch` est opt-in via `tools.web.enabled` (permission `webfetch`, fetch Core borné).

| Outil | Raison |
| --- | --- |
| `question` | UI ACP elicitation non garantie |
| `todowrite` | pas d'UI dédiée |
| `websearch` | provider externe |
| `generate_image` / `generate_video` | média lourd |
| `artifact_*` | hors périmètre |
| `automation` | Paseo gère les schedules |
| `machine` | hors périmètre |
| `worktree_*` | Paseo gère les worktrees |
| `request_secret` | secrets via env/config |
| `classify` | modèle spécialisé |

Ils peuvent être réactivés par config/plugin en phase 2.

## 11. Délégation ACP

### Terminal (MVP)

Paseo 0.18.2 annonce `terminal: true` :

- `shell` passe par `terminal/*` par défaut ;
- timeout/annulation via `terminal/kill` puis `release` ;
- les permissions restent Harsnake.

### Filesystem (optionnel)

Paseo 0.18.2 annonce `fs.readTextFile: false` et `fs.writeTextFile: false` :

- `read`/`write`/`edit` restent locaux par défaut ;
- `tools.fs = "client"` est opt-in, seulement si les deux capabilities sont vraies ;
- `glob`/`grep` restent locaux.

Un mode `tools.shell.mode = "auto" | "client" | "local"` et `tools.fs.mode = "local" | "client"` est prévu.

## 12. Critères d'acceptation

1. `read` pagine et ne dépasse jamais 200 lignes par défaut.
2. `write`/`edit` sont atomiques.
3. `edit` refuse une chaîne non unique.
4. `glob`/`grep` ignorent les dossiers lourds.
5. `shell` tue le groupe de processus au timeout.
6. `task` retourne un résumé, pas tout le transcript.
7. `skill` ne charge le corps qu'à la demande.
8. `mcp` ne charge pas tous les schémas.
9. Une sortie de 1 Mo est stockée.
10. Aucun outil n'écrit sur stdout.

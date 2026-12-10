# 06 — Outils : contrat et registre

## 1. Objectif

Un outil est une capacité exécutable exposée au modèle. Harsnake privilégie **peu d'outils, bien décrits, bornés**, plutôt qu'un catalogue exhaustif.

## 2. Contrat

```ts
interface Tool<I, O> {
  name: string
  description: string
  input: Schema<I>
  output?: Schema<O>
  execute: (input: I, context: ToolContext) => Effect.Effect<ToolResult<O>, ToolError>
  metadata?: ToolMetadata
  idempotent?: boolean
  durable?: DurableSpec
  freeform?: { field: string }
  permission: PermissionSpec
}
```

### ToolContext

```ts
{
  sessionID: SessionID
  messageID: SessionMessage.ID
  callID: string
  cwd: string
  signal: AbortSignal
  progress: (update: Progress) => Effect<void>
  tool: (name, input) => Effect<ToolResult> // appels imbriqués, si autorisé
}
```

### ToolResult

```ts
{
  content: Array<
    | { type: "text"; text: string }
    | { type: "file"; path: string; mime: string }
    | { type: "image"; path: string; mime: string }
  >
  metadata?: Record<string, unknown>
  output?: O
}
```

### ToolError

```ts
{
  code: string
  message: string
  retryable?: boolean
  details?: Record<string, unknown>
}
```

## 3. Règles

1. L'input est validé avant exécution.
2. Un input invalide produit une erreur lisible, pas un crash.
3. La sortie est bornée (voir `09`).
4. Un outil ne doit jamais écrire sur stdout.
5. Un outil coopère à l'annulation (`signal`).
6. Un outil ne doit pas fuiter de secret.
7. Un outil ne doit pas exécuter de code arbitraire sans permission.
8. Un outil qui écrit est sérialisé par chemin.
9. Un outil idempotent peut être rejoué ; les autres non.
10. Un outil durable peut survivre à la fin du step.

## 4. Registre

### 4.1 MVP

Le registre Harsnake remplace les plugins d'outils Core pour le MVP. Il expose :

| Outil | Phase |
| --- | --- |
| `read` | MVP |
| `write` | MVP |
| `edit` | MVP |
| `glob` | MVP |
| `grep` | MVP |
| `shell` | MVP |
| `task` | MVP |
| `skill` | MVP |
| `mcp` | MVP (gateway) |

Les outils Core non utilisés (`generate_image`, `generate_video`, `question`, `todowrite`, `webfetch`, `websearch`, `artifact_*`, `automation`, `machine`, `worktree_*`) sont désactivés.

### 4.2 Enregistrement

```ts
registry.register(tool)
registry.list({ agent, policy })
registry.get(name)
registry.remove(name)
```

- le nom est unique ;
- un outil désactivé n'apparaît pas dans le snapshot ;
- un outil ajouté par un plugin (phase 2) est préfixé.

### 4.3 Snapshot

`registry.snapshot({ agent, policy })` retourne les définitions stables pour un step :

- nom ;
- description ;
- schéma d'input ;
- schéma d'output (si utile au modèle) ;
- indicateur `freeform` ;
- ordre stable.

Le snapshot est mis en cache par `(agent, policyVersion, toolsetVersion)`.

## 5. Permissions

Chaque outil déclare :

```ts
{
  action: string
  resource: (input) => string[]
  save?: string[]
  metadata?: (input) => Record<string, unknown>
}
```

Exemples :

| Outil | Action | Ressource |
| --- | --- | --- |
| `read` | `read` | chemin |
| `write`/`edit` | `edit` | chemin |
| `glob`/`grep` | `read` | motif/chemin |
| `shell` | `shell` | commande |
| `task` | `task` | agent/description |
| `skill` | `skill` | id |
| `mcp` | `mcp` | serveur/outil |

Le wrapper de permission :

1. évalue la policy locale ;
2. si `allow`, exécute ;
3. si `deny`, erreur ;
4. si `ask`, envoie `session/request_permission` ;
5. applique `once`/`always`/`reject`.

## 6. Sorties et troncature

### 6.1 Budget

- défaut : 6 000 caractères par résultat ;
- `read` : 200 lignes max ;
- `grep` : 50 matches max ;
- `shell` : 8 000 caractères + chemin du log complet ;
- `glob` : 500 chemins max ;
- `task` : 2 000 caractères de résumé.

### 6.2 Tool output store

Si la sortie dépasse le budget :

1. écrire le contenu complet dans `<data>/tool-output/<id>`;
2. renvoyer un extrait ;
3. renvoyer le chemin ;
4. indiquer comment lire la suite (`read path offset limit`).

Le modèle ne reçoit jamais 1 Mo de texte.

### 6.3 Images et PDF

- images : attaches si le modèle les supporte ;
- PDF : attaches si le modèle les supporte ;
- sinon : chemin + métadonnées ;
- taille max : 10 Mio par fichier.

## 7. Erreurs

| Code | Sens |
| --- | --- |
| `INVALID_INPUT` | schéma invalide |
| `NOT_FOUND` | fichier/session inexistant |
| `PERMISSION_DENIED` | refus |
| `CANCELLED` | annulation |
| `TIMEOUT` | timeout |
| `OUTPUT_TOO_LARGE` | sortie non stockable |
| `EXECUTION_FAILED` | échec |
| `UNSUPPORTED` | non supporté |

Une erreur d'outil est un **résultat** pour le modèle, pas une exception non contrôlée.

## 8. Idempotence

- `read`, `glob`, `grep`, `skill`, `mcp` (lecture) : idempotents ;
- `write`, `edit` : non idempotents (mais un replay avec le même contenu est sûr si le fichier est inchangé) ;
- `shell` : non idempotent par défaut ;
- `task` : non idempotent.

Un outil non idempotent interrompu est marqué `indeterminate` ; il n'est pas rejoué automatiquement.

## 9. Durabilité

Un outil durable déclare :

```ts
{
  start: (input, ctx) => Effect<Json>
  wait: (data, ctx) => Effect<Result>
  cancel: (data, ctx) => Effect<void>
}
```

MVP : seul `task` (sous-agent) est durable. `shell` long peut être passé en background plus tard.

## 10. Sécurité

- Les chemins sont résolus et canonicalisés.
- Un chemin hors `cwd`/`additionalDirectories` exige `external_directory`.
- Un symlink qui sort de la racine est refusé.
- Les secrets ne sont jamais dans les descriptions d'outils.
- Un outil MCP est une source non fiable.
- Une commande shell est visible dans la permission.

## 11. Tests

- input invalide ;
- annulation ;
- timeout ;
- sortie énorme ;
- permission refusée ;
- replay ;
- chemin hors racine ;
- symlink ;
- fichier binaire ;
- encodage non UTF-8.

## 12. Critères d'acceptation

1. Un outil inconnu produit une erreur claire.
2. Un input invalide ne crash pas.
3. Une sortie de 1 Mo est stockée, pas injectée.
4. Un refus de permission ne termine pas la session.
5. Un outil annulé ne laisse pas de processus enfant.
6. Un outil non idempotent n'est pas rejoué.
7. Le registre ne expose que les outils autorisés.
8. Le snapshot est stable entre deux steps identiques.
9. Les descriptions tiennent dans le budget.
10. Aucun secret dans les logs.

# Outils

## 1. Le registre

`packages/core/src/tool.ts` expose `Tool.Service`, un registre **éditable** de définitions d'outils. Chaque plugin interne enregistre ses outils via `ctx.tool.transform(editor => editor.add(...))`.

Le registre maintient :

- `tools` : map nom → outil enregistré ;
- `definitions` : conversion en `ToolDefinition` du package `@opencode/ai` (une seule fois à l'enregistrement) ;
- des **namespaces** (regroupement sans changer le nom vu par le modèle) ;
- des **snapshots** pour Code Mode.

### Édition

```ts
editor.add(tool)
editor.update(id, tool => { ... })
editor.remove(id)
editor.namespace(namespace)
editor.list()
editor.get(id)
```

Un outil est identifié par un `id` stable (`opencode.tool.read`, etc.) et un `name` exposé au modèle. Deux outils ne peuvent pas partager un nom ; une collision est une `RegistrationError`.

## 2. Définition d'un outil

```ts
{
  name, description,
  input: Schema,
  output?: Schema,
  execute: (input, context) => Effect<Result>,
  toModelOutput?: (result) => Content,
  metadata?: ...,
  durable?: ...,
  idempotent?: boolean,
  freeform?: { field: string },
  codeMode?: { input, output },   // variante pour les scripts
}
```

- `input`/`output` : schémas Effect (ou Standard Schema) décodés à l'appel ;
- `execute` reçoit un `Tool.Context` : `sessionID`, `messageID`, `CallID`, `agent`, `progress`, `cancel`, `tool` (appels imbriqués), `signal` ;
- `Result` contient du contenu modèle (`text`, `file`, `image`) et des métadonnées ;
- `toModelOutput` permet de séparer le résultat riche du texte envoyé au modèle ;
- `durable` décrit les phases d'un outil long (Code Mode, shell) ;
- `idempotent` autorise un replay sans double effet ;
- `freeform` permet au modèle de fournir un texte brut ou un JSON autour d'un champ requis.

## 3. Cycle d'exécution

1. Le runner résout l'outil par nom.
2. Il décode l'input ; une erreur devient un résultat d'outil en erreur, pas un crash.
3. Il évalue la **permission** (`PermissionPolicy`) : allow, deny, ask.
4. Si `ask`, une requête est publiée et le step attend la réponse.
5. `execute` produit un `Result` ou échoue.
6. Le résultat est normalisé (`normalizeContent`), tronqué si nécessaire (`ToolOutput`), puis projeté dans `session_part`.
7. Un événement `session.tool.success` ou `session.tool.failed` est publié.

Les outils sont lancés **après la fin du stream** (sauf `providerExecuted`), en parallèle quand le provider le permet.

## 4. Snapshots et Code Mode

`Tool.snapshot(policy)` produit une vue filtrée des outils pour un agent :

- seuls les outils autorisés par la policy sont inclus ;
- les descriptions peuvent être adaptées au mode Code Mode ;
- les outils sont convertis en catalogue `CodeModeCatalog` (nom, schéma, description) ;
- le snapshot est daté et peut être jeté (`discard`) quand l'agent change.

`Tool.check(input)` valide un appel sans l'exécuter. `Tool.codeModeTools` retourne la variante script.

## 5. Catalogue des outils internes

### Fichiers et recherche

| Outil | Rôle | Permission |
| --- | --- | --- |
| `read` | lit un fichier ou un répertoire, texte/image/PDF, pagination | `read` |
| `write` | écrit un fichier (création ou remplacement) | `edit` |
| `edit` | remplace une chaîne exacte dans un fichier | `edit` |
| `patch` | applique un patch unifié | `edit` |
| `glob` | liste des fichiers par motif | `read` |
| `grep` | recherche ripgrep | `read` |
| `cd` | change le répertoire de travail de la session | `read`/`external_directory` |
| `search` | recherche dans les sessions | `read` |

`read` préfixe chaque ligne par son numéro, plafonne à 2 000 lignes ou 50 Kio par appel et retourne `next` pour la page suivante. Les fichiers hors Location déclenchent `external_directory`.

### Exécution

| Outil | Rôle | Permission |
| --- | --- | --- |
| `shell` | exécute une commande, streame la sortie, timeout puis background | `shell` |
| `execute` | exécute un programme Code Mode | `shell`/`execute` |
| `cancel` | annule un job | `task`/`shell` selon le job |
| `interrupt` | interrompt la session courante | — |
| `subagent` | délègue à une session enfant | `task` |
| `question` | pose une question structurée | `question` |
| `todowrite` | met à jour la todo list de session | — |

`shell` choisit le shell configuré, exécute dans l'**Environment** résolu, tronque les grosses sorties et conserve le fichier complet. En Code Mode, il n'a ni timeout ni background : la commande va jusqu'au bout.

### Web et médias

| Outil | Rôle | Permission |
| --- | --- | --- |
| `webfetch` | récupère une URL | `webfetch` |
| `websearch` | recherche web via le provider configuré | `websearch` |
| `generate_image` | génère une image (job) | `task`/`image` |
| `generate_video` | génère une vidéo (job) | `task`/`video` |
| `classify` | classifie/score sans génération de texte | — |

### Mémoire et artefacts

| Outil | Rôle |
| --- | --- |
| `skill` | active une skill et charge son contenu |
| `request_secret` | demande un secret write-only (flag `env_secrets`) |
| `opencode` | namespace de méta-outils (`models`, etc.) |
| `models` | liste les modèles disponibles |
| `artifact_create`, `artifact_read`, `artifact_update`, `artifact_delete` | gèrent les artefacts |
| `automation` | namespace `create`, `list`, `pause`, `resume`, `delete` |
| `machine` | namespace `list`, `copy`, `move`, `forward`, `unforward` |
| `list_mcp_events`, `list_mcp_resources`, `read_mcp_resource` | accès MCP |
| `classify` | décisions calibrated (predicate/choice/score) |

Les outils `providerExecuted` (recherche native, code interpreter, etc.) sont déclarés par le provider et seulement enregistrés par OpenCode.

## 6. Résultats et troncature

`ToolOutput` (`packages/core/src/tool-output.ts`) :

- `MAX_LINES = 2_000`, `MAX_BYTES = 50 Kio` par défaut (config `tool_output`) ;
- au-delà, le contenu complet est écrit dans `<data>/tool-output/tool_<id>` ;
- le modèle reçoit un préambule tronqué avec le chemin du fichier complet ;
- rétention : 7 jours.

Les images sont normalisées (MIME, taille) et peuvent être attachées même si le programme ne les retourne pas (Code Mode). Les PDF sont acceptés par `read`.

## 7. Permissions et policy

Chaque outil déclare l'action qu'il exige. `PermissionPolicy.evaluate(policy, action, resource)` retourne :

- `allow` : exécution ;
- `deny` : résultat d'erreur immédiat, sans demande ;
- `ask` : requête utilisateur.

Actions principales : `read`, `edit`, `external_directory`, `shell`, `task`, `webfetch`, `websearch`, `skill`, `question`, `mcp`, `artifact_publish`, et les actions de policy `provider.use`, `tool.use`, `integration.connect`, `mcp.use`, `plugin.use`.

Les règles de session, d'agent et de config sont combinées ; une règle `deny` l'emporte sur `allow`, et `ask` est le défaut prudent.

## 8. Erreurs

`ToolFailure` et `Tool.Error` normalisent :

- input invalide ;
- permission refusée ;
- annulation ;
- timeout ;
- erreur d'exécution ;
- résultat manquant.

Un outil ne doit jamais lever une exception non contrôlée : le runner convertit un defect en résultat d'erreur pour que le modèle puisse réagir.

## 9. Bonnes pratiques d'écriture d'outil

1. Décrire **quand** utiliser l'outil, pas seulement ce qu'il fait.
2. Valider l'input par un schéma ; ne pas parser à la main.
3. Borner les sorties ; utiliser `ToolOutput` pour les gros contenus.
4. Déclarer `idempotent` seulement si un replay est sûr.
5. Coopérer à l'annulation (`ctx.signal`, `cancel`).
6. Ne pas demander de permission si l'action est déjà couverte par une règle `allow`.
7. Retourner des chemins absolus et des identifiants exacts.

## 10. Fichiers de référence

- `packages/core/src/tool.ts` : registre, snapshots, exécution.
- `packages/core/src/tool/runtime.ts` : décodage, normalisation, settle.
- `packages/core/src/tool/plugin/*.ts` : outils internes.
- `packages/core/src/tool-output.ts` : troncature et rétention.
- `packages/core/src/file-access.ts` : résolution des chemins et permissions de lecture.
- `packages/schema/src/tool.ts` : contrats publics.
- `specs/v2/tools.md` : spec de référence.

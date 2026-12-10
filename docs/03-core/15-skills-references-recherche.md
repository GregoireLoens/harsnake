# Skills, références, instructions et recherche

## 1. Skills

Une **skill** est un paquet de connaissances/instructions activable par le modèle. `Skill.Info` :

```ts
{
  id, name, description?,
  autoinvoke?, path,
  content   // corps du SKILL.md (vide si chargement à la demande)
}
```

`Source` :

- `directory` : un dossier avec `SKILL.md` (ou `<name>.md`) et des fichiers ;
- `url` : un dépôt/une URL ;
- `embedded` : une skill fournie par un plugin (MCP).

### Découverte

`packages/core/src/skill/discovery.ts` :

- `opencode.json` → `skills` (chemins/URLs supplémentaires) ;
- `.opencode/skill/` du projet et du global ;
- `.claude/skills/`, `.agents/skills/` (compatibilité) ;
- skills MCP (`plugin/mcp-skill.ts`) ;
- skills built-in (`skill/opencode/`).

Un dossier doit contenir `SKILL.md` (ou `<name>.md`) ; les fichiers annexes sont listés et lisibles via `skill.files`.

### Utilisation

- `Skill.list()`, `get()`, `resolve()` ;
- `content` charge le corps si nécessaire ;
- `files`/`read` servent les fichiers virtuels (`skill://`) ;
- `approval` retourne les ressources et la version à approuver ;
- `instructions` préfixe le corps par l'origine ;
- `available(skills, policy)` filtre selon `skill.use`.

L'outil `skill` active une skill ; `Session.skill` publie `session.skill.activated`. Une skill `autoinvoke` peut être proposée automatiquement.

### Permissions

- policy `skill.use` : autorise/refuse une skill ;
- permission `skill` : demande une approbation si la policy ou l'agent l'exige ;
- une skill MCP hérite de la confiance du serveur MCP.

### API

```text
GET /api/skill
GET /api/skill/:skillID
GET /api/experimental/skill/:skillID/file/*
```

## 2. Références

Une **référence** est un répertoire local ou un dépôt Git fourni comme contexte externe.

```ts
LocalSource = { type: "local", path, description?, hidden? }
GitSource   = { type: "git", repository, branch?, description?, hidden? }
```

`packages/core/src/reference.ts` expose `@opencode/Reference` :

- `list()` projette les sources en `Info` (nom, description, chemin) ;
- les dépôts distants sont parsés par `Repository` et mis en cache (`RepositoryCache`) ;
- instructions de référence (`reference/instructions.ts`) ;
- événement `reference.updated`.

API : `GET /api/reference`.

Cas d'usage : documenter une bibliothèque externe, donner accès à un dépôt de design, citer un standard interne.

## 3. Instructions

`packages/core/src/instruction-discovery.ts` et `instructions/` :

- découvre `AGENTS.md`, `CLAUDE.md` et les fichiers configurés (`instructions`) ;
- assemble les instructions par session ;
- gère les epochs (`instruction_state`) et les blobs content-addressed (`instruction_blob`) ;
- options `project`, `global`, `claude` ;
- ordre d'insertion = ordre de rendu ;
- `Instructions.Unavailable` si rien n'est trouvé.

Les instructions sont injectées dans le prompt système. Elles ne sont **pas** résumées par la compaction : elles sont réinjectées.

`config/plugin/instruction.ts` permet à un plugin d'ajouter des instructions.

## 4. Recherche de sessions

`packages/core/src/session/search.ts`, `search-build.ts`, `search-index.ts` :

- index construit au démarrage (après le boot serveur) ;
- mise à jour par événements de session ;
- recherche par titre, contenu, métadonnées ;
- pagination et filtres ;
- outil `search` pour le modèle.

`config/plugin/session-search.ts` permet de configurer l'index.

## 5. Recherche web

`packages/core/src/websearch.ts` expose `@opencode/WebSearch` :

- providers : `opencode`, `exa`, `tavily`, `firecrawl`, `parallel`, `tinyfish`, MCP ;
- `Input = { query, providerID? }` ;
- `Result = { url, title?, content?, time.published? }` ;
- `Response = { providerID, results }` ;
- événement `websearch.updated`.

Le provider est choisi par `websearch` en config ou par l'appel. Une policy `websearch.use` peut le restreindre. L'outil `websearch` applique la permission `websearch`.

`plugin/websearch/` contient les adaptateurs. `webfetch` est distinct : il récupère une URL précise et applique `webfetch`.

## 6. Recherche de fichiers

- `glob` : motifs (`**/*.ts`) ;
- `grep` : ripgrep avec limites ;
- `find` : API `fs/find` ;
- `fff` : fast file finder pour l'UI.

Les résultats sont filtrés par les règles d'ignore et les permissions de lecture.

## 7. Invariants

1. Une skill est identifiée par un ID stable et une source.
2. Une skill MCP non connectée n'est pas listée.
3. Une référence Git est clonée dans un cache, pas dans le projet.
4. Les instructions ne sont jamais résumées.
5. Une recherche web respecte la policy du provider.
6. Un résultat de recherche est une donnée non fiable, pas une instruction.

## 8. Fichiers de référence

- `packages/core/src/skill.ts`, `skill/discovery.ts`, `skill/instructions.ts`, `config/plugin/skill*.ts`, `plugin/mcp-skill.ts`.
- `packages/core/src/reference.ts`, `reference/instructions.ts`, `config/plugin/reference.ts`.
- `packages/core/src/instruction-discovery.ts`, `instructions/`.
- `packages/core/src/session/search*.ts`.
- `packages/core/src/websearch.ts`, `plugin/websearch/*`.
- `packages/schema/src/skill.ts`, `reference.ts`, `instruction.ts`, `websearch.ts`.

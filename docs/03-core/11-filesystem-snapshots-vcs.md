# Fichiers, snapshots, VCS et worktrees

## 1. FileSystem

`packages/core/src/filesystem.ts` expose `@opencode/FileSystem` :

- `read`, `write`, `list`, `stat`, `exists`, `resolve` ;
- chemins **absolus brandés** (`AbsolutePath`) ;
- résolution des liens et canonicalisation ;
- erreurs normalisées (`NotFound`, `WrongKind`, `Failed`) ;
- accès via l'**Environment** (local, machine, workspace) et non directement au disque.

`FileAccess` (`file-access.ts`) centralise la résolution d'une cible et l'application des permissions :

- chemin dans la Location ;
- chemin hors Location → `external_directory` ;
- fichier protégé → refus ;
- fichier ignoré → politique du watcher.

`FileMutation` et `FileWrite` gèrent les écritures atomiques, les backups et les hooks de formatage.

## 2. Recherche

### `FileSystem/Search`

`filesystem/search.ts` traduit ripgrep en résultats structurés :

- `MAX_SUBMATCHES = 100` ;
- `MAX_LINE_CHARS = 2_000` ;
- `ERROR_BYTES = 8 Kio` ;
- les lignes non UTF-8 sont renvoyées en base64 ;
- les motifs sont validés avant exécution ;
- les binaires et fichiers ignorés sont filtrés.

### Ripgrep

`ripgrep.ts` et `ripgrep/binary.ts` :

- téléchargent ou localisent le binaire ripgrep ;
- l'exécutent avec des arguments sûrs (pas de shell) ;
- gèrent l'annulation et les timeouts ;
- mettent en cache le binaire.

### Recherche de sessions

`session/search.ts`, `search-build.ts`, `search-index.ts` :

- index construit au démarrage ;
- mise à jour par événements ;
- recherche plein texte et par métadonnées ;
- pagination.

## 3. Watchers

- `filesystem/watcher.ts` : surveillance native (inotify/FSEvents/ReadDirectoryChanges) avec debounce.
- `filesystem/location-watcher.ts` : combine watcher et Git pour publier `FileSystem.Event.Changed` (`add`, `change`, `unlink`).
- `filesystem/location-watcher-policy.ts` : décide des chemins à ignorer (`.git`, `node_modules`, artefacts, etc.).
- `filesystem/file-watch.ts` : abonnements ciblés pour l'API `fs/watch`.
- `filesystem/fff.ts` (+ variantes Bun/Node/workerd) : fast file finder.
- `filesystem/protected.ts` : chemins interdits (secrets, config sensible).

Le watcher est **best-effort** : un événement manqué ne doit pas corrompre l'état ; les lectures font foi.

## 4. Snapshots

`packages/core/src/snapshot.ts` expose `@opencode/Snapshot` :

- `capture()` : capture l'état de la Location (arbre content-addressed via Git) ;
- `files(compare)` : liste les fichiers modifiés ;
- `diff(compare)` : produit des `FileDiff.Info` ;
- `restore(...)` : restaure un état ;
- `capture` retourne `undefined` si les snapshots sont désactivés, non supportés ou en échec best-effort.

Les snapshots servent :

- au revert (`session.revert.stage`) ;
- aux diffs de tour ;
- à Code Mode ;
- à l'UI de review.

Sur un environnement non local (machine distante, workspace), le service est un **noop** : les snapshots ne traversent pas le réseau.

## 5. VCS

`packages/core/src/vcs.ts` expose `@opencode/Vcs` :

```ts
Adapter = {
  info(), base(), branches(), status(), diff(), initialize(providerID)
}
```

- providers : Git (`plugin/vcs/git.ts`), Mercurial (`plugin/vcs/hg.ts`) ;
- `State.Transformable<VcsEditor>` permet de changer de provider ;
- `vcs/patch.ts` normalise les patches ;
- événements : `vcs.branch.updated`, `vcs.updated`.

Endpoints :

```text
GET  /api/vcs
POST /api/vcs/init
GET  /api/vcs/base
GET  /api/vcs/status
GET  /api/vcs/branch
GET  /api/vcs/diff
```

Le VCS alimente les diffs, le statut des fichiers, les branches et l'initialisation d'un dépôt.

## 6. Worktrees

`packages/core/src/worktree.ts` expose `@opencode/Worktree` :

- `list(projectID)` ;
- `create(input, current?)` ;
- `remove` ;
- `refresh` ;
- `directory.ts` résout le chemin cible ;
- `git.ts` exécute les commandes Git ;
- `strategies.ts` permet aux plugins d'enregistrer des stratégies de création.

Table `worktree` : id, projet, branche, chemin, statut, dates.

Endpoints :

```text
GET    /api/worktree
POST   /api/worktree
DELETE /api/worktree
POST   /api/worktree/refresh
```

Outils : `worktree_create`, `worktree_list`, `worktree_remove`.

Un worktree est un checkout Git séparé, utilisé pour isoler une session ou une tâche. Les stratégies permettent de choisir la base, le nom et le chemin.

## 7. Formatter

`packages/core/src/formatter.ts` expose `@opencode/v2/Formatter` :

- détecte le formatter par extension ;
- vérifie que l'exécutable existe ;
- exécute Prettier/Biome ou un built-in ;
- applique le résultat au fichier ;
- `State.Transformable` pour enregistrer des formatters ;
- `formatter/builtins.ts` couvre JS/TS, CSS, HTML, JSON, YAML, Markdown, etc.

Le formatter est appelé après une écriture/édition, selon la config. Il ne doit pas bloquer indéfiniment : timeout et fallback.

## 8. Edit et patch

- `edit` remplace une chaîne exacte, avec vérification d'unicité.
- `patch` applique un diff unifié, avec contexte et dry-run possible.
- Les deux passent par `FileMutation` : permissions, snapshot, formatage, événements.
- Une erreur de contexte est retournée au modèle avec un extrait pour l'aider à corriger.

## 9. Invariants

1. Un chemin est toujours résolu et canonicalisé avant permission.
2. Une écriture est atomique (fichier temporaire + rename) quand possible.
3. Un snapshot est capturé **avant** une mutation destructive.
4. Un diff est calculé sur des contenus, pas sur des timestamps.
5. Un worktree ne partage pas son index avec le dépôt principal.
6. Le formatter ne doit jamais perdre de contenu en cas d'échec.

## 10. Fichiers de référence

- `packages/core/src/filesystem.ts`, `filesystem/*`, `ripgrep*`, `file-access.ts`, `file-mutation.ts`, `file-write.ts`.
- `packages/core/src/snapshot.ts`, `vcs.ts`, `vcs/patch.ts`, `worktree.ts`, `worktree/*`, `formatter.ts`, `formatter/builtins.ts`.
- `packages/protocol/src/groups/fs.ts`, `vcs.ts`, `worktree.ts`.
- `packages/schema/src/filesystem.ts`, `vcs.ts`, `worktree.ts`, `file-diff.ts`, `snapshot.ts`.

# Projets, workspaces, espaces et état

## 1. Project

`packages/core/src/project/` expose `@opencode/Project`.

Un **projet** identifie une racine de travail :

- `Project.ID` ;
- répertoires rattachés (`project_directory`) ;
- provider VCS, branche de base ;
- icône, nom, métadonnées ;
- sessions, worktrees, automatisations.

Le projet est résolu à partir de la Location (répertoire courant, `.git`, config). `Project.ID.global` représente le contexte global (hors projet).

### Cycle

- création à la première session dans un répertoire ;
- ajout/suppression de répertoires ;
- sweep périodique (`Project.sweepNode`) pour nettoyer les projets vides ;
- événements `project.updated`.

API : `GET /api/project`, `GET /api/project/:projectID`, `PATCH /api/project/:projectID`.

## 2. Workspace

`packages/core/src/workspace/` expose `@opencode/Workspace`.

Un **workspace** est un environnement connecté (machine, conteneur, worktree, cloud) qui peut exécuter du travail pour un projet.

- `Workspace.ID` (`wrk_`) ;
- driver de connexion (`workspace-connector.ts`) ;
- statut (`workspace.status`) ;
- inventaire des fichiers (`workspace/files`) ;
- artefacts et médias ;
- événements `workspace.ready`, `workspace.failed`.

API : `GET/POST /api/workspace`, `GET/PATCH/DELETE /api/workspace/:id`, `GET /api/workspace/:id/files`.

Un workspace peut être :

- local (worktree) ;
- distant (machine) ;
- cloud (Workerd/console).

`Workspace.keepWarm` et `pollInterval` contrôlent le maintien en vie.

## 3. Space

`packages/core/src/space/` expose `@opencode/Space` : un **regroupement de sessions** (projet, équipe, contexte) avec ses propres événements (`Space.Event.Definitions`) injectés dans le flux SSE.

- table `space` ;
- `SpaceStore` gère l'inventaire ;
- les événements d'espace sont ajoutés au flux `/api/event` par l'extension du feed ;
- API `/api/space`.

Un space n'est pas une frontière de sécurité : c'est une organisation logique.

## 4. Location et Instance (rappel)

- **Location** : répertoire de travail + workspace optionnel.
- **Instance** : graphe de services compilé pour une Location (voir `01-architecture/03-location-instance-services.md`).
- **LocationServiceMap** : cache et canonicalisation des instances.
- **LocationLifecycle** : ouverture/fermeture, état `closed`.
- **LocationActivity** : garde une Location active tant qu'elle a du travail.
- **LocationWatcher** : surveillance fichiers et Git.

## 5. State.Transformable

De nombreux services (Agent, Command, Config, Formatter, Provider, Model, Skill, Tool, Vcs…) implémentent `State.Transformable` :

```ts
interface Transformable<Editor> {
  transform: (f: (editor: Editor) => void) => Effect<void>
  reload: Effect<void>
}
```

- `transform` applique une mutation atomique ;
- `reload` reconstruit l'état depuis les sources ;
- `State.changes` produit un flux de snapshots ;
- un changement publie un événement (`agent.updated`, `command.updated`, etc.).

C'est le mécanisme qui permet aux plugins de modifier un registre à chaud sans redémarrer la Location.

## 6. KV

`packages/core/src/kv/` expose un stockage clé-valeur dans SQLite (`kv`) :

- `get`, `set`, `delete`, `list` ;
- TTL ;
- utilisé pour les caches MCP, les invitations machine, les flags, les migrations ;
- pas de transaction multi-clés implicite : utiliser la base pour les invariants forts.

## 7. SharedCache

`packages/core/src/shared-cache.ts` :

- cache partagé entre sessions/Locations pour les données coûteuses (catalogue, modèles) ;
- invalidation par événement ;
- pas de secret en clair.

## 8. Warming

`packages/core/src/plugin/warming.ts` et `session/warming` :

- garde des sessions récemment actives « chaudes » avec des requêtes modèle transitoires ;
- désactivé par défaut (`warming`);
- réduit la latence du premier token ;
- facture des tokens : à activer en conscience.

## 9. Project overlay

Quand le flag `project_overlay` est actif, la config du projet peut être complétée par `~/.config/opencode/project/<projectID>/`. C'est un overlay **personnel** : il ne modifie pas le dépôt et reste au-dessus de la config projet mais sous `OPENCODE_CONFIG_CONTENT` et les réglages managés.

## 10. Invariants

1. Un projet ne contient pas de secrets.
2. Un workspace est une frontière d'exécution, pas une frontière de confiance automatique.
3. Un space est une organisation, pas une ACL.
4. Une Location fermée ne doit plus recevoir de travail.
5. Un `State.Transformable` publie un événement après mutation.
6. Le KV n'est pas une file de messages durable : l'inbox de session l'est.

## 11. Fichiers de référence

- `packages/core/src/project/*`, `workspace/*`, `space/*`, `location*.ts`, `instance.ts`.
- `packages/core/src/state.ts`, `kv/*`, `shared-cache.ts`, `plugin/warming.ts`.
- `packages/schema/src/project.ts`, `workspace.ts`, `space.ts`.
- `packages/protocol/src/groups/project.ts`, `space.ts`, `location.ts`.

# Location, Instance et graphe de services

## 1. Pourquoi ces concepts

OpenCode peut ouvrir plusieurs projets dans un même processus serveur. Chaque projet a sa configuration (`opencode.json`), ses plugins, ses serveurs MCP, ses modèles disponibles, ses règles de permission et son état Git. Il fallait donc :

- une clé d'identité stable pour « un répertoire de travail » → **Location** ;
- un graphe de services compilé et mémoïsé pour cette clé → **Instance** ;
- un cache qui démarre, réutilise, invalide et arrête ces graphes → **LocationServiceMap**.

## 2. Location

### Structure

```ts
// packages/schema/src/location.ts
Location.Ref = {
  directory: AbsolutePath
  workspaceID?: WorkspaceID
}
```

- `directory` est toujours absolu.
- `workspaceID` est optionnel. Son absence signifie **placement local implicite** ; sa présence réserve la Location à un workspace explicite (worktree managé, workspace synchronisé).
- `Location.Info` ajoute le projet résolu : `{ id, directory, canonical }`, et éventuellement `vcs`.

### Canonicalisation

`LocationServiceMap.canonical(ref)` (`packages/core/src/location-service-map.ts`) :

- normalise le chemin avec la sémantique POSIX ou Windows selon la plateforme et le préfixe ;
- supprime le séparateur final (hors racine) ;
- conserve `workspaceID`.

But : éviter de compiler deux instances pour `/repo`, `/repo/` et `C:\repo\` sur Windows.

### Résolution du projet

`Location.layer(ref)` (`packages/core/src/location.ts`) :

1. lit `EnvironmentHost` (le chemin est-il local ?) ;
2. persiste le projet seulement si le chemin est un répertoire valide (ou s'il s'agit d'un workspace explicite) ;
3. appelle `Project.resolve(directory)` ;
4. expose `{ directory, workspaceID, project, vcs }`.

`Project.resolve` (`packages/core/src/project.ts`) remonte les marqueurs `.git`/`.hg` pour trouver la racine, persiste le projet en base, détecte le VCS et gère l'archivage/désarchivage. La racine est calculée sans exécuter Git, car les permissions en dépendent.

### Distinctions

| Concept | Sens |
| --- | --- |
| **Project** | Identité persistée d'un dépôt/checkout (id, canonical, icône, VCS) |
| **Location** | Un chemin de travail + un workspace optionnel, rattaché à un Project |
| **Workspace** | Un espace de travail managé (worktree, distant), avec statut et cycle de vie |
| **Space** | Regroupement supérieur (organisation de workspaces) |

## 3. Instance

### Définition

Une Instance est **le graphe de services compilé pour une Location**. Le graphe est déclaré dans `packages/core/src/instance.ts` sous forme de liste de nœuds :

```ts
const nodes = [
  App.node,
  Location.node,
  LocationLifecycle.node,
  Environment.node,
  Environments.node,
  Config.node,
  Flag.node,
  Agent.node,
  Artifact.node,
  Command.node,
  Reference.node,
  Rpc.node,
  WebSearch.node,
  Integration.node,
  Provider.node,
  Model.node,
  ModelResolver.node,
  AISDK.node,
  Plugin.node,
  PluginHooks.node,
  InstancePlugins.node,
  PluginSupervisor.node,
  WorktreeStrategies.node,
  FileSystemSearch.node,
  FileSystem.node,
  ShellSelect.node,
  Pty.node,
  Shell.node,
  Skill.node,
  InstructionBuiltIns.node,
  InstructionDiscovery.node,
  FileAccess.node,
  FileMutation.node,
  FileWrite.node,
  Formatter.node,
  Mcp.node,
  Permission.node,
  Tool.node,
  CodeModeSnapshotSweep.node,
  ToolOutput.node,
  Image.node,
  SkillInstructions.node,
  EnvSecretInstructions.node,
  ReferenceInstructions.node,
  Form.node,
  Generate.node,
  Voice.node,
  UsageLimits.node,
  McpTool.node,
  SessionInstructions.node,
  SessionRunnerModel.node,
  SessionCompaction.node,
  SessionTitle.node,
  SessionContext.node,
  Snapshot.node,
  SessionRunnerLLM.node,
  ServerHandoff.node,
  CodeModeRepl.node,
  BlobStore.node,
  Vcs.node,
  LocationWatcher.node,
]
```

L'ordre n'est pas décoratif : `LayerNode` construit les dépendances dans l'ordre et permet de remplacer un nœud.

### Services globaux vs Location-scoped

- **Globaux** : `App`, `Database`, `Bus`, `Project`, `LocationServiceMap`, `EnvironmentHost`, `Job`, etc. Ils sont construits une fois par hôte (`LayerNode.Host`) et partagés.
- **Location-scoped** : `Config`, `Provider`, `Model`, `Tool`, `Permission`, `Mcp`, `Plugin`, `FileSystem`, `Snapshot`, `Lsp`, `Pty`, `SessionRunner*`, etc.

`Instance.globals(replacements)` compile la « stage 1 » (les globaux). `Instance.layer(ref, options)` compile la « stage 2 » (le graphe de la Location) en réutilisant l'hôte global.

### Options d'instance

```ts
Instance.layer(ref, {
  plugins?: InstancePlugins.List
  discovery?: boolean       // false = mode vanilla, sans scan de config/plugins/AGENTS.md
  replacements?: LayerNode.Replacements
  host?: LayerNode.Host
})
```

- `discovery: false` est utilisé par les tests, les contextes isolés et certains hôtes : la config projet/globale, les plugins de répertoire et la découverte d'instructions sont désactivés. Les valeurs explicites (un chemin de skill, une commande MCP) restent honorées.
- `replacements` permet d'injecter des implémentations de test ou des variantes (par exemple un `Config` en mémoire).
- `host` permet de partager les globaux entre plusieurs instances.

### Erreurs de boot

Une instance peut échouer si le répertoire n'existe pas (`FileSystem.DirectoryNotFoundError`). Les autres échecs sont des defects : ils indiquent un bug de construction du graphe, pas une condition utilisateur.

## 4. LocationServiceMap

### Rôle

`LocationServiceMap` (`packages/core/src/location-service-map.ts`) est un **cache de graphes compilés** :

- clé : `{ ref, instance?: { owner, key } }` ;
- valeur : un `Context.Context<Instance.Services>` ;
- politique : `LayerMap` avec `idleTimeToLive: Infinity` (les instances saines restent chargées).

### Cycle de vie

1. **Premier accès** : `get(ref)` compile les globaux (stage 1) puis l'instance (stage 2). Le build est enregistré dans `builds` avant d'attendre la config, pour qu'une invalidation puisse le détacher.
2. **Réutilisation** : les appels suivants retournent le même contexte.
3. **Invalidation** (`invalidate(ref)`) : ferme tous les scopes d'instances de la Location (défaut et privées), puis retire l'entrée. Utile quand la config racine change, qu'un workspace est déplacé ou qu'un boot a échoué.
4. **Reload** (`reload`) : reconstruit toutes les instances en laissant chaque build se terminer, même si l'un échoue.
5. **Arrêt** : les instances sont fermées concurremment, puis les globaux. Un timer de debug logge les instances « tenues » plus de 30 secondes.

### Instances privées

`instances(build)` permet d'enregistrer un builder d'instances privées, indexées par `{ owner, key }`. C'est utilisé par les sous-agents ou les contextes qui ont besoin d'un graphe variante dans la même Location (par exemple un agent avec des plugins différents). Les instances privées partagent le cycle de vie de la Location.

### Observabilité

- `keys` liste les Locations avec au moins une instance en cache.
- `has` indique si une instance (défaut ou privée) est en cache.
- `onBoot` notifie les listeners à l'entrée en cache (utilisé par les watchers et l'UI).

## 5. Instance.provide : de la Session aux services

`Instance.Service` (`packages/core/src/instance/service.ts`) expose :

```ts
provide(session: Session.Info): <A, E, R>(effect) => Effect<A, E | Error, Exclude<R, Services>>
live?(session): Effect<boolean>
```

L'implémentation par défaut (`selector(locations)`) fournit les services de `session.location`. C'est le point d'entrée utilisé partout dans Core :

```ts
yield* instance.provide(session)(SessionRunner.Service.use(...))
```

Conséquences :

- une opération de session lit toujours la config de **sa** Location ;
- un outil peut être défini dans une Location A et exécuté pour une session de la Location B sans mélange ;
- les tests peuvent fournir une instance factice.

## 6. Exemple concret : deux projets

```text
Location A (/home/me/projet-a)        Location B (/home/me/projet-b)
  Config A (modèle Anthropic)           Config B (modèle local)
  Plugin A                              Plugin B
  MCP A                                 MCP B
  Tool registry A                       Tool registry B
        │                                      │
        └──────────┬───────────────────────────┘
                   │
          Database + Bus + Project (globaux)
```

Une session de A ne voit jamais les outils de B. Un événement de A est routé par le bus global mais filtré par agrégat/Location.

## 7. Pièges et invariants

- Ne jamais construire une instance « à la main » hors de `LocationServiceMap` : on perdrait l'invalidation et le partage des globaux.
- Ne pas oublier `canonical()` avant d'utiliser une `Location.Ref` comme clé.
- `workspaceID` absent ≠ workspace « local » explicite : c'est un placement implicite, réservé au futur clustering.
- Une instance ne doit pas être partagée entre Locations, même si les chemins sont des symlinks : la canonicalisation ne résout pas les symlinks, elle normalise seulement la forme.
- Le boot d'une instance ne doit pas déclencher un autre boot de Location depuis le même fiber (deadlock détecté et erreur explicite dans `LocationServiceMap`).

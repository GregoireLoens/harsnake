# core-patch

Patch minimal de `@opencode/core@2.5.1` pour le profil `core.profile: "lean"`.

## Pourquoi

`AppNodeBuilder` construit `LocationServiceMap` et `Instance.layer` sans transmettre de
remplacements d'enfant. Harsnake a besoin de remplacer des nœuds de Location (artefacts,
génération, voix, web search, formulaires, RPC, worktrees, outils MCP directs) sans
supprimer les services correspondants du graphe.

Le patch ajoute un paramètre `childReplacements` à :

- `buildLocationServiceMap(replacements, childReplacements)`
- `AppNodeBuilder.build(root, replacements, childReplacements)`

Il est ensuite passé à `Instance.layer(ref, { host, replacements })`.

## Application

`npm install` exécute `scripts/patch-core.mjs`, qui copie les fichiers de
`vendor/core-patch/dist/` dans `node_modules/@opencode/core/dist/`.

Si les scripts sont désactivés :

```bash
npm run patch:core
```

## Régénération

Après une mise à jour de Core :

```bash
npm run vendor:core
npm run patch:core
```

Le script télécharge le tarball npm, applique les remplacements et réécrit
`vendor/core-patch/dist/`. Il échoue si les motifs attendus ont changé.

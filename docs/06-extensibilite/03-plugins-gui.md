# Plugins GUI

## 1. Paquets

| Paquet | Rôle |
| --- | --- |
| `@opencode/gui-plugins` | 16 built-ins, exports `./renderer`, `./main`, `./schemes`, `./terminal`, `./debug/options` |
| `@opencode/plugin/gui` | SDK public : core, registries, host APIs, Solid, réactivité |
| `@opencode/plugin/gui/main` | API du processus main (dont `MenubarItem`) |
| `@opencode/plugin/gui/host` | `compose`, protocole de bridge, évaluateur de bundle |
| `@opencode/plugin/gui/builtin` | API réservées aux built-ins |
| `@opencode/plugin/gui/file`, `/review`, `/browser`, `/updater` | contrats spécialisés |
| `@opencode/plugin/gui/vite` | plugin Vite `gui()` |

## 2. Définition

```ts
Plugin.define({
  id?, os?, stores?, icons?, i18n?,
  setup?(ctx) { ... },
  main?,
})
```

`setup` reçoit un `SetupContext` :

- `ctx.add` : enregistrer une contribution ;
- `ctx.provide`, `ctx.use` : services ;
- `ctx.main` : API du processus main ;
- `ctx.stores` : stores persistants ;
- `ctx.icons` ;
- `ctx.t`, `ctx.plural` : i18n ;
- `ctx.ui`, `ctx.layout` ;
- `ctx.sessions` ;
- `ctx.storage` ;
- `ctx.desktop` ;
- `ctx.embeds` ;
- `ctx.signal` : annulation.

L'hôte attribue l'ID : clé de `compose` pour un built-in, ID du plugin serveur pour un bundle tiers. Tous les identifiants créés (commandes, panels, clés de stockage, contrats, IPC) sont préfixés.

## 3. Registres

`packages/plugin/src/gui/registries.ts` :

| Registre | Processus | Rôle |
| --- | --- | --- |
| `Command` | window | commande de palette, raccourci, slash command |
| `MenuItem` | window | menu : side panel, ajout de serveur, ligne de serveur |
| `Panel` | window | onglets de la région latérale de session |
| `SettingsPage` | window | page de réglages, section, lignes |
| `Server` | window | source de serveurs (SSH, WSL…) |
| `LinkHandler` | window | ouverture de liens locaux |
| `TitlebarItem` | window | pastille dans la barre de titre |
| `ComposerPill` | window | pastille au-dessus du composer |
| `CodeBlock` | window | rendu personnalisé de blocs de code |
| `CodeBlockAction` | window | action à côté de « Copier » |
| `Slot` | window | contenu injecté dans un emplacement |
| `Style` | window | CSS importé `?inline` |
| `Theme` | window | thème de couleurs |
| `FileViewer` | window | visionneuse de fichiers |
| `MenubarItem` | main | menu natif |

Slots publics : `window.bottom`, `session.header`, `session.location.menu`, `session.panel.end`.

Slots built-in : `session.location.workspace`, `session.location.branch.menu`, `session.location.path.menu`, `session.panel.new`, `session.panel.new.list`.

## 4. Chargement

### Built-in

L'hôte charge directement les entrées composées : renderer au démarrage, main au lancement.

Le renderer enveloppe chaque entrée dans `eager()` : le setup de fenêtre est chargé avec l'app, l'UI lourde reste derrière `lazy()`.

### Tiers

1. le sidecar expose le plugin et son bundle `./gui-experimental` ;
2. l'hôte main liste les plugins actifs non built-in ;
3. vérifie `features.gui` et réserve l'ID ;
4. `evaluateMain` évalue le bundle CommonJS via `new Function("require", "module", "exports", code)` ;
5. les définitions et bundles sont poussés aux fenêtres ;
6. chaque fenêtre évalue avec `pluginDefinition` (`packages/app/src/runtime/plugin/module.ts`) ;
7. `plugin-gui-machine.ts` attend la première liste (timeout **10 s**), met en cache par révision et publie les plugins ;
8. un échec isole le plugin, les autres restent actifs.

## 5. Build

`gui()` (`packages/plugin/src/gui/vite.ts`) :

- compilation Solid ;
- sortie CommonJS unique `dist/gui-experimental.cjs` ;
- imports dynamiques inlinés ;
- externalisation stricte des modules fournis par l'app (`effect`, `solid-js`, `@opencode/plugin/gui`, etc.) ;
- un module hôte non fourni fait échouer le build.

## 6. Sécurité

**Il n'y a pas de sandbox.**

- `evaluatePluginBundle` documente que le code est « trusted as much as the server that runs the app » ;
- un plugin avec `main` obtient les privilèges du processus main (fichiers, réseau, Electron) ;
- un bundle de fenêtre est limité par la liste de modules, mais reste du JavaScript exécuté dans le renderer ;
- la séparation `main`/window est une frontière de **conception et de cycle de vie**, pas de sécurité ;
- un plugin GUI doit être aussi fiable que le serveur.

## 7. Built-ins

| Plugin | Contributions |
| --- | --- |
| `context` | `Slot session.header`, `BuiltinPanel` contexte |
| `btw` | `BuiltinPanel` |
| `debug` | `Command`, `Slot` |
| `terminal` | `BuiltinSlot`, `BuiltinCommand`, `MenuItem`, `Panel`, `Style` ; ghostty/node-pty |
| `file` | `BuiltinPanel`, `BuiltinSlot`, `LinkHandler`, `Style` ; `FileViewer` |
| `review` | `BuiltinPanel`, `LinkHandler`, `MenuItem`, `SettingsPage` |
| `details` | `BuiltinPanel`/`Panel`, `BuiltinSlot`, `Slot`, `Command`, `Style` |
| `browser` | `Command` (~10), `MenubarItem`, `BuiltinPanel`, `BuiltinCommand`, `BuiltinAppLink`, `BuiltinPromptGate`, `SettingsPage`, `LinkHandler`, `Style` ; main avec panes, profils, historique, permissions de sites |
| `pairing` | `SettingsPage`, `Command` ; main |
| `updater` | deux `TitlebarItem`, deux `SettingsPage`, `Command` ; electron-updater |
| `ssh` | `Server`, `MenuItem`, `Style` ; main |
| `wsl` | `Server`, `MenuItem`, `Style` ; `os: ["windows"]` ; main |
| `microsoft-office` | trois `FileViewer` (document, spreadsheet, presentation), wasm en `lazy()` |
| `sources` | `Panel`, `LinkHandler` |
| `goal` | `ComposerPill`, `Style` |
| `mcp-app` | `BuiltinPanel` |

Certains built-ins n'ont qu'une locale anglaise (`pairing`, `btw`, `microsoft-office`, `sources`, `goal`, `mcp-app`).

## 8. Règles de conception

`packages/gui-plugins/AGENTS.md` impose :

- lifetimes (`onCleanup`, `ctx.signal`) ;
- stores déclarés (`Store.global`, `Store.session`, stockage runtime) ;
- `bindPlugin` ;
- réactivité Solid fine ;
- UI lourde en `lazy()` ;
- i18n via `ctx.t` ;
- tests de logique à côté du code.

## 9. Exemples de contributions

### Commande

```ts
ctx.add("command", {
  id: "my-command",
  title: "My command",
  run: () => { ... },
})
```

### Panneau

```ts
ctx.add("panel", {
  id: "my-panel",
  title: "My panel",
  render: () => <MyPanel />,
})
```

### Slot

```tsx
<Slot name="session.header">{() => <MyHeader />}</Slot>
```

### Settings

```ts
ctx.add("settingsPage", {
  id: "my-settings",
  title: "My settings",
  render: () => <MySettings />,
})
```

## 10. Débogage

- `packages/gui-plugins/src/debug/options.ts` ;
- `plugin-gui-machine.ts` expose l'état de chargement ;
- un plugin en échec est isolé et visible dans l'inventaire ;
- les bundles sont mis en cache par révision ;
- vérifier la liste des modules autorisés en cas d'échec d'évaluation.

## 11. Fichiers de référence

- `packages/gui-plugins/src/renderer.ts`, `src/main.ts`, `src/debug/options.ts`.
- `packages/plugin/src/gui/` : `index.ts`, `host.ts`, `registries.ts`, `file.ts`, `main.ts`, `vite.ts`.
- `packages/app/src/runtime/plugin/root.tsx`, `host.tsx`, `module.ts`, `plugin-gui-machine.ts`, `builtins.ts`, `panels.tsx`.
- `packages/gui-plugins/README.md`, `AGENTS.md`.

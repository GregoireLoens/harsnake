# TUI (interface terminal)

## 1. Rôle

`packages/tui` (`@opencode/tui`, 2.5.1) n'est pas une simple couche d'affichage : c'est une **application SolidJS complète** rendue dans le terminal via OpenTUI. Elle porte :

- le bootstrap et le renderer OpenTUI ;
- l'arbre de contextes (client, données, route, thème, keymap, terminaux, plugins…) ;
- les écrans accueil/session/plugin et les dialogues ;
- la synchronisation SSE avec le serveur ;
- la saisie enrichie, les keybinds modaux, les thèmes ;
- un système de plugins à slots ;
- un frontend distinct, `mini`.

Le package expose `src/index.tsx` (`run`, `TuiInput`, `LogProvider`, `useLog`) et des sous-chemins (`./config`, `./config/keybind`, `./editor`, `./mini`, `./mini/tool`, `./plugin/discovery`).

## 2. Bootstrap

`src/app.tsx` (≈ 1 500 lignes) contient `run`, écrit avec `Effect.fn`. Il :

1. construit l'environnement d'exécution Effect ;
2. crée le renderer avec `createCliRenderer` (`targetFps: 60`, `exitOnCtrlC: false`, `useKittyKeyboard: {}`, `useMouse`, `externalOutputMode: "passthrough"`) ;
3. ajuste `TMPDIR` vers `XDG_RUNTIME_DIR` si disponible ;
4. monte l'arbre de providers Solid et `App` ;
5. gère le « terminal handoff » (passation du renderer).

Variables utiles :

| Variable | Effet |
| --- | --- |
| `OPENCODE_DRIVE` | mode simulation/pilotage |
| `OPENCODE_STORY` | ouvre une story du storybook |
| `OPENCODE_ROUTE` | ouvre directement une route |
| `OPENCODE_FAST_BOOT` | évite l'écran de chargement initial |
| `OPENCODE_TUI_CHANNEL` | canal de stockage local (`local`, `dev`, release) |

L'ordre des providers est structurant : `LogProvider`, `ExitProvider`, `EpilogueProvider`, `TuiAppProvider`, `ErrorBoundary`, puis chemins, stockage, lifecycle, terminal, démarrage, presse-papiers, arguments, config, keymap, toasts, route, client, permissions, données, i18n, onglets, terminaux, thème, MCP client, préférences, stash de prompt, dialogues, historique, éditeur, attention, mises à jour, panneaux, médias, plugins.

## 3. Arborescence

| Dossier | Contenu |
| --- | --- |
| `src/component/` | 72 composants : prompt, onglets, session-frame, terminal-pane, patch-diff, palette, usage, devtools, dialogues |
| `src/config/` | configuration TUI, keybinds, variante V1 |
| `src/context/` | 31 contextes : client, événements, données, route, i18n, préférences, stockage, onglets, terminaux, médias, permissions, keymap, thème, éditeur, lifecycle |
| `src/routes/` | `home.tsx`, `session/index.tsx` et sous-modules (`form`, `permission`, `message-parts`, `group-view`, `rows`, `find`, `gallery`, `mount-budget`, `anchors`) |
| `src/ui/` | dialog, dialog-select, toast, layout, border, export |
| `src/theme/` | 42 fichiers, dont ~30 thèmes JSON |
| `src/plugin/` | contexte, API, rendu, builtins, découverte, structure, watch |
| `src/feature-plugins/` | plugins intégrés `home/`, `prompt/`, `sidebar/`, `system/` |
| `src/prompt/` | historique, stash, modèles de prompt |
| `src/mini/` | frontend terminal séparé (`opencode mini`) |
| `src/util/` | chemins, formatage, fichiers, permissions, todo, strings |
| `src/devtools/`, `src/simulation/` | monitoring et scénarios |

## 4. Routes et dialogues

Le routeur (`src/context/route.tsx`) ne connaît que trois routes :

- `home` → `src/routes/home.tsx` ;
- `session` → `src/routes/session/index.tsx` ;
- `plugin` → route fournie par un plugin.

Il n'y a **pas** de route « settings » ou « models » : ce sont des dialogues superposés (`src/ui/dialog.tsx`), empilés via le contexte de dialogue. Tailles normalisées : `medium` 60 colonnes, `large` 88, `xlarge` 116 ; un mode modal pousse le keymap `modal`.

L'écran session (`session/index.tsx`, ≈ 4 200 lignes) orchestre le transcript, le scroll, les ancres, la recherche, l'export, les permissions, les formulaires, les onglets, le terminal et les raccourcis. Sous-vues :

- `form.tsx` : questions structurées ;
- `permission.tsx` : demandes d'autorisation ;
- `message-parts.tsx` : rendu des parties de message ;
- `group-view.tsx` : groupes raisonnement/exploration ;
- `rows.ts` : modélisation des lignes du transcript ;
- `dialog-fork.tsx`, `dialog-timeline.tsx`, `dialog-message.tsx`, `dialog-execute.tsx`.

Les vues modèles/providers sont `src/component/dialog-model.tsx` et `dialog-integration.tsx`. Les réglages passent par `dialog-config.tsx`, `dialog-theme-list.tsx`, `dialog-experiments.tsx`. MCP a `dialog-mcp.tsx` et un panneau latéral. Les sessions sont listées par `dialog-session-list.tsx` et gérées par `session-tabs.tsx` (≈ 1 800 lignes). Les worktrees/workspaces ont leurs dialogues dédiés.

## 5. État et synchronisation serveur

`src/context/client.tsx` crée la connexion via `createClientConnection` (`@opencode/client/solid`), expose un émetteur d'événements typé et gère un PTY persistant ainsi qu'un cache média. `src/context/event.ts` fournit l'émetteur. `src/context/data.tsx` s'appuie sur `createData` du client : lectures API mises en cache dans un store Solid, projections d'événements serveur.

La connexion (`packages/client/src/solid/connection.ts`) :

- états `connected`, `connecting`, `reconnecting` ;
- attend `server.connected` comme poignée de main ;
- regroupe les événements par lots de 10 ms ;
- timeout de connexion 2 s ;
- watchdog d'inactivité 45 s (keepalive serveur 15 s) ;
- reconnexion après 1 s ;
- callback `reconnect` et `resync` explicite ;
- invalidation des lectures en cache à la reconnexion.

`src/context/client-mcp.tsx` réagit à `server.connected` pour réenregistrer le serveur MCP client « tui », qui expose les outils du TUI au modèle sous le préfixe `tui_`.

Le stockage local (`src/context/storage.tsx`) écrit dans `state/<channel>/tui` avec des verrous de fichiers. Les onglets sont persistés (portée `global` ou `cwd`, ancre de scroll par session, pile de fermeture limitée à 25, historique limité à 100). L'overlay de reconnexion est retardé de 1 s (reconnexion) ou 5 s (connexion initiale) pour éviter un flash.

## 6. Composants structurants

- **Prompt** : `src/component/prompt/index.tsx` — texte, curseur, autocomplétion, commandes slash, pièces jointes, mode shell `!`, stash, historique, couches keymap.
- **Onglets** : `src/component/session-tabs.tsx` — horizontal/vertical, redimensionnement souris, non-lus, numérotation, réouverture.
- **Transcript** : `session/index.tsx` + `message-parts.tsx` + `group-view.tsx` + `rows.ts` + grouping (`grouping/session.ts`, `tree.ts`). Groupes `activity`, `reasoning`, `exploration`, `instructions` repliables.
- **Diffs** : `patch-diff.tsx` et plugin `DiffViewer`.
- **Terminaux** : `terminal-pane.tsx`, `session-terminals.tsx`, PTY persistants (`persistent-pty.added/removed/updated`), filtrage des touches du leader.
- **Sidebar** : feature-plugins `context`, `limit`, `mcp`, `todo`, `footer`.
- **Palette** : `command-palette.tsx`.
- **Devtools** : `devtools-bar.tsx` (métriques serveur, thème, outils, UI ; échantillonnage 2 s, rétention 30 s).

## 7. Keybinds, édition, thèmes

Le keymap (`src/context/keymap.tsx`, ≈ 530 lignes) s'appuie sur `@opentui/keymap`. Il expose :

- des **couches** (`createLayer`) et des modes (`global`, `composer`, `modal`, `normal`, `shell`, `menu`, `find`, `form`) ;
- un `mode.push` conditionnel ;
- un **leader temporisé** (`registerTimedLeader`, par défaut `Ctrl+X`) ;
- des métadonnées `palette`/`slash` pour la palette et les commandes `/`.

Les définitions sont dans `src/config/keybind.ts` (≈ 370 lignes) : sessions, modèle (`<leader>m`, F2), agent (`<leader>a`, Shift+Tab), variante (`Ctrl+T`), MCP, usage, provider, stash, onglets (`<leader>1`…`<leader>0`), which-key (`Ctrl+Alt+K`). Les keybinds `session.share`/`unshare` sont dépréciés : le partage de session n'existe plus.

L'éditeur externe est accessible via `<leader>e` (`src/editor.ts`, `src/context/editor.ts`). Les thèmes sont gérés par `src/theme/index.ts`, `discovery.ts`, `resolve.ts`, `v1.ts`, `color.ts`, `component.ts`, `system.ts`, avec les thèmes `opencode`/`opencode-classic` V2 et de nombreux JSON (ayu, catppuccin, dracula, everforest…). Les tokens sont choisis par **rôle sémantique**, pas par couleur brute (règle `AGENTS.md`).

## 8. Fonctionnalités

- **Sessions** : création, reprise, fork, timeline, renommage, undo/redo, export, onglets.
- **Agents/modèles** : sélection, variantes, providers.
- **Permissions** : `src/routes/session/permission.tsx`, calcul dans `src/util/permission.ts` (lectures, éditions, shells, sous-agents, LSP).
- **Questions** : `form.tsx`, `util/form.ts`, mode keymap `form`, gestion de la pile de dialogues.
- **Fichiers** : attachement via `@`, références, parties de message.
- **LSP** : pas d'écran autonome ; diagnostics/actions dans les permissions, outils et messages.
- **MCP** : dialogue, panneau, client MCP TUI.
- **Plugins** : système à slots (voir ci-dessous).
- **Export** : `dialog-export-options.tsx` (Markdown/JSON, projet/temp, thinking/tools/sanitize, presse-papiers).
- **Worktrees/workspaces** : dialogues dédiés, changements de fichiers.
- **Médias** : visualiseur, posters, limites de débit.

Le partage de session n'existe plus ; l'export et le handoff entre sessions le remplacent.

## 9. Système de plugins TUI

`src/plugin/context.tsx` gère les générations d'activation, le rechargement à chaud et les registres Markdown/math. `src/plugin/api.tsx` expose services hôtes, slots et dialogues. `src/plugin/render.tsx` fournit `Slot` et `PluginRoute`. `src/plugin/structure.ts` résout les placements `prepend`, `append`, `before`, `after`, `replace`. `src/plugin/builtins.ts` déclare les builtins : HomeFooter, PromptFooter, PromptBtw, Context, Limit, Mcp, Todo, Footer, Notifications, Plugins, Stats, Merman, Latex, DiffViewer, Storybook (optionnel).

Les plugins TUI peuvent :

- ajouter des commandes, keybinds, slots, routes, dialogues ;
- contribuer des rendus Markdown (Mermaid, LaTeX) ;
- ajouter des panneaux de sidebar ;
- écouter les événements serveur.

## 10. Performance

- **Budget de montage** : `mount-budget.ts` définit `rowWeight` (groupe replié = 1, déplié = ses enfants) et calcule les fenêtres `rowsBefore`/`rowsAfter`.
- **Backfill** : `TRANSCRIPT_BACKFILL_CHUNK = 60` ; la queue est montée d'abord, puis la fenêtre s'étend au scroll et au resize.
- **Lignes masquées plutôt que détruites** ; ancres (`createTimelineAnchors`) pour restaurer la position.
- **Dimensions mémorisées par axe** pour éviter les recalculs sur les resize verticaux.
- **60 FPS** visés ; médias limités ; `devtools-bar` surveille la boucle d'événements (`monitorEventLoopDelay`) et la mémoire.
- Benchmark dédié : `perf/transcript-resize.tsx`.

## 11. Intégration CLI

La CLI n'implémente pas la TUI : `packages/cli/src/commands/handlers/default.ts` importe `@opencode/tui` et appelle `run({ app, server, args, config, updater, packages, environment, terminalHandoff, log })`. Les flags viennent de `packages/cli/src/commands/commands.ts`. Le script racine `dev:live` lance la TUI de développement contre le serveur managé, avec `OPENCODE_TUI_CHANNEL=dev` et le mot de passe récupéré via `opencode service get password`.

`src/mini/` est un frontend distinct, lancé par `opencode mini`, avec son propre runtime, son scrollback, son transport `stream-v2` et son footer.

## 12. Documentation interne

- `packages/tui/AGENTS.md` : expériences dans `src/component/dialog-experiments.tsx`, gatées par `config.experimental`; infrastructure permanente.
- `AGENTS.md` racine : `dev:live`, stories (`src/feature-plugins/system/storybook`), tokens de thème.
- Docs utilisateur : `services/site/src/docs/content/cli/tui.mdx` (workflows, projets, contexte, shell, commandes, modèles, sessions, historique, éditeur) et `services/site/src/docs/v1/content/tui.mdx`.

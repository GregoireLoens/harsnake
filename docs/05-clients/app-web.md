# Application web

## 1. Rôle

`packages/app` (`@opencode/app`, 2.5.1) est l'application cliente **SolidJS** d'OpenCode V2. C'est une **SPA Vite**, pas une application SolidStart. Elle est utilisée :

- dans un navigateur (web) ;
- dans Electron (desktop) ;
- en PWA ;
- comme base de l'interface mobile.

Entrées exposées : `.`, `./desktop`, `./desktop-menu`, `./loopback`, `./i18n/desktop-native`, `./vite`, `./index.css`.

## 2. Bootstrap

`src/entry.tsx` :

1. charge la locale initiale (`loadInitialLocale`) ;
2. lit `auth_token` dans l'URL, le décode avec `authFromToken`, puis le retire via `history.replaceState` ;
3. restaure la dernière route PWA en mode standalone ;
4. enregistre le service worker en production ;
5. initialise Sentry si `VITE_SENTRY_DSN` ;
6. construit un serveur HTTP initial depuis `web.currentServerUrl` ;
7. rend `PlatformProvider > AppBaseProviders > AppInterface`, avec `KeyboardInsets` et `PwaRoutePersistence`.

`src/app.tsx` empile :

`ThemeProvider`, `LanguageProvider`, `UiI18nBridge`, `ErrorBoundary`, `QueryProvider` (TanStack Solid Query), `DialogProvider`, `PluginRoot`, `FileComponentProvider`, `ServersProvider`, `SettingsProvider`, puis le routeur.

Le root du routeur monte : `TabsProvider`, `GlobalProvider`, `SessionTitleRegeneratorProvider`, `ProjectIconsProvider`, `CommandProvider`, `DesktopCommands`, `VoiceProvider`, `VoiceOverlay`, `KeySequenceHint`.

## 3. Routes

| Route | Fichier | Rôle |
| --- | --- | --- |
| `/` | `src/home/route.tsx` | accueil, projets/sessions récents |
| `/automations` | `src/automations/route.tsx` | automatisations |
| `/settings` | `src/settings/shell.tsx` | réglages (`?tab`, `?server`, `?project`, `?subtab`) |
| `/server/:serverKey/session/:id` | `src/session/route.tsx` | session ciblée |
| `/new-session` | `src/new-session/route.tsx` | session brouillon |
| `/components` | `src/lab/lab.tsx` | lab (DEV/beta uniquement) |

`src/shell/routes/routes.tsx` définit `AppRoutes`, le lazy loading et `preloadRoute`. `AppLayout` affiche `ConnectServerScreen` tant qu'aucun serveur n'est visible ou si le serveur refuse les identifiants.

La session est résolue par `src/session/resolution-machine.ts` et `session-resolution.ts` ; les états de chargement/indisponibilité sont rendus dans `session/screen.tsx` et `server-unavailable-panel.tsx`.

## 4. État par serveur

`GlobalProvider` (`src/runtime/server/runtime.tsx`) crée/détruit des contrôleurs par `ServerConnection.key` :

- SDK (`src/runtime/server/api.ts`) ;
- synchronisation (`sync.tsx`) ;
- `createData` de `@opencode/client/solid` ;
- rétention de session ;
- projets, notifications, handoff, auto-approbation des permissions.

### Santé

`health.ts` et `health-machine.ts` interrogent `/api/info` toutes les **10 s**. États : `healthy`, `unauthorized`, `unreachable`, `checking`, `incompatible`, `starting`, `auth`, `stopped`.

### TanStack Query

`src/app.tsx` désactive `refetchOnReconnect`, `refetchOnWindowFocus`, `refetchOnMount`. `sync.tsx` gère :

- une requête `bootstrap` par scope ;
- les queries `config` et `path` ;
- la liste des projets ;
- l'inventaire des worktrees ;
- les invalidations sur `worktree.updated`, `config.updated`, `agent.updated`.

La mise à jour de configuration est encore désactivée : le code lève une erreur explicite avec un `TODO`.

### SSE

`src/runtime/server/client.tsx` crée le SDK (`OpenCode.make`) et une source d'événements :

- `createClientConnection` (`@opencode/client/solid`) ;
- `flushInterval: 16` ;
- `reconnect` ;
- `resync` au changement d'endpoint et au retour de veille ;
- `SharedEvents` (capacité 4096) fan-out.

### Persistance locale

`src/runtime/persistence/storage.ts` :

- `localStorage` + `messageSync` ;
- clés `opencode.global.dat`, `opencode.window` ;
- codecs Effect Schema (`schema.ts`) ;
- `Persist`/`persisted` ;
- cache 500 entrées / 8 Mio ;
- avertissement en cas d'échec d'écriture.

### Onglets

`src/shell/tabs/tabs.tsx` persiste les onglets session/brouillon, la mémoire d'onglet, la fermeture/réouverture.

## 5. Session et timeline

`src/session/screen.tsx` compose :

- la timeline ;
- le panneau latéral ;
- le panneau inférieur ;
- la région du composer ;
- les vues mobiles.

`src/session/route.tsx` fournit `LocationProvider`, `SessionUIProvider`, `FileProvider`, `ComposerPersistenceProvider`, `CommentsProvider`.

### Timeline

- `src/session/timeline/message-timeline.tsx` et `controller.tsx` ;
- `virtualizer.tsx` : TanStack Virtual, `ScrollView`, extraction de plages, écritures de scroll différées ;
- `cache.ts` : timelines montées par session ;
- rendu détaillé dans `packages/session-ui/src/timeline` et `timeline-next` ;
- citations, suivi du scroll, recherche, diffs de tour (`turn-diffs`).

Le rendu des scripts Code Mode est piloté par `scriptDiffs` et les réglages `newTimeline`/`newCodeModeTimeline`.

### Composer

`src/composer/composer.tsx` :

- machine de soumission (`machine.ts`, `submit.ts`, `submission-state.ts`) ;
- pièces jointes ;
- éditeur ;
- suggestions ;
- historique ;
- commandes slash ;
- commentaires (`comments.tsx`) ;
- citations ;
- retry ;
- persistance (`persistence.tsx`) ;
- composer vocal (`voice/composer.tsx`).

### Permissions et questions

- `src/session/requests/permission-machine.ts` : `PERMISSION_REPLY_TIMEOUT_MS = 15_000`, décisions `once`/`always`/`reject`, état par tentative ;
- docks `session-permission-dock.tsx`, `session-question-dock.tsx` ;
- auto-approbation globale/projet (`auto-approve.ts`) pilotée par `settings/model.tsx`.

## 6. Fonctionnalités

### Projets et sessions

- accueil avec recherche ;
- création de session brouillon ;
- sélection de projet/workspace ;
- fork, revert, handoff, suppression, export ;
- régénération de titre ;
- onglets et historique.

### Fichiers, diffs, terminaux, navigateur

Ces surfaces viennent des **plugins GUI intégrés** (`packages/gui-plugins/src/renderer.ts`) :

`context`, `btw`, `debug`, `terminal`, `file`, `review`, `details`, `browser`, `pairing`, `updater`, `ssh`, `wsl`, `microsoft-office`, `sources`, `goal`, `mcp-app`.

Côté app :

- `src/workspaces/files/*` : arbre, cache de contenu, watcher, artefacts ;
- `src/workspaces/files/artifact.ts` : `MAX_MEDIA_BYTES = 256 Mio`, détection binaire ;
- `SessionReviewToggle` dans `session/header/session-header-actions`.

### Réglages

Onglets racine (`src/settings/route.ts`) :

`general`, `appearance`, `notifications`, `shortcuts`, `projects`, `workspaces`, `providers`, `models`, `roles`, `secrets`, `extensions`, `servers`, `experimental`, `about`.

Pages projet : `general`, `workspaces`, `extensions` (sous-onglets `mcps`, `plugins`, `skills`, `lsps`).

`src/settings/model.tsx` persiste apparence, permissions, workspaces, notifications, sons, options expérimentales.

### Providers et modèles

`src/providers/models/*` : pickers, presets, gestion, sélection.
`src/providers/connect/*` : connexions ChatGPT, console, MCP, limites d'usage.
`src/settings/roles/*` : rôles/agents.

### MCP et plugins

`src/runtime/plugin/root.tsx` monte :

- l'hôte de plugins ;
- les builtins ;
- les serveurs de plugins ;
- les commandes, pages de réglages, thèmes, régions de panneaux.

Les dialogues MCP sont dans `src/providers/connect/mcp*.tsx` ; le sous-onglet `mcps` dans `settings/providers/extensions.tsx`.

### Palette et commandes

`src/shell/commands/command.tsx` :

- `PALETTE_ID = "command.palette"` ;
- `COMMAND_SEARCH_ID = "commands.search"` ;
- `DEFAULT_PALETTE_KEYBIND = "mod+k,mod+shift+p"` ;
- keymaps, chords, suspension, migration des raccourcis.

### Notifications, thème, i18n

- `src/shell/notifications/*` : lu/non-lu, sons, coordinateur, toasts ;
- `ThemeProvider` (`@opencode/ui/theme/context`), `theme-picker.tsx` ;
- i18n (`src/runtime/i18n/language.tsx`) : plus de 60 locales, dont `fr.ts`, `zh.ts`, `zht.ts` ; usage obligatoire de `language.t`/`language.plural`.

### Mobile

`src/shell/shell.tsx` et `home/route.tsx` utilisent `createMediaQuery("(max-width: 767px)")`. La session a des vues mobiles et un cache de vues montées.

## 7. Architecture des machines à états

`AGENTS.md` impose :

- des machines **pures** (`transition(state, event)`) ;
- des pilotes I/O séparés ;
- des sélecteurs ;
- des tests de transition.

Dossiers `*-machine.ts` : composer, session/requests, settings, shell/commands, gui-plugins. Cette discipline rend les comportements testables sans DOM.

## 8. Performance

- virtualisation de la timeline ;
- cache par session ;
- écritures de scroll regroupées ;
- `refetchOn*` désactivés ;
- PWA avec précache sélectif ;
- benchmark `strobe` avant modification de session/timeline (règle `AGENTS.md`) ;
- régressions historiques documentées : sauts de scroll, focus perdu, coût du transcript.

## 9. PWA

`vite.pwa.ts` :

- `generateSW` ;
- `registerType: "prompt"` ;
- fallback navigation `/index.html` ;
- exclusion de `/api` et `/auth` ;
- exclusion des assets Office du précache.

`src/runtime/platform/pwa.ts` restaure uniquement `/`, `/new-session` et les routes de session, et refuse tout `auth_token`.

## 10. Intégration serveur

- client généré `@opencode/client/promise` ;
- familles : `agent`, `command`, `config`, `credential`, `event`, `generate`, `integration`, `mcp`, `model`, `plugin`, `permission`, `provider`, `reference`, `websearch`, `session`, `skill`, `vcs`, `worktree` ;
- `OpenCode.make({ baseUrl, fetch, headers })` ;
- `Authorization: Basic` si mot de passe (`authTokenFromCredentials` encode `opencode:<password>`) ;
- auth web par `?auth_token`, saisie manuelle, ou pairing/QR ;
- médias en références `media:<hash>` ;
- `fileStreamUrl` seulement sans mot de passe ; sinon URL à ticket.

## 11. Desktop

`src/desktop.ts`, `vite.js` et `src/runtime/platform/*` fournissent :

- fenêtres natives ;
- menus ;
- contrôles de barre de titre ;
- `SettingsWindowShell` ;
- pont de plugins.

## 12. Tests

Scripts : `test:unit`, `test:browser`, `test:e2e`, `test:components`, `test:stability`, benchmarks `perf/*.bench.ts`, Playwright dans `e2e/` et `test-browser/`.

## 13. Fichiers de référence

- `packages/app/src/entry.tsx`, `app.tsx`, `index.ts`, `desktop.ts`.
- `src/shell/routes/routes.tsx`, `shell/shell.tsx`, `shell/tabs/tabs.tsx`, `shell/commands/command.tsx`.
- `src/runtime/server/{runtime,client,sync,registry,health,health-machine,current,api}.tsx|ts`.
- `src/session/{route,screen}.tsx`, `session/timeline/*`, `session/requests/*`.
- `src/settings/{shell.tsx,route.ts,pages.ts,model.tsx}`.
- `src/runtime/plugin/{root,host,builtins,panels}.tsx`.
- `packages/client/src/solid/data.ts`, `packages/client/src/solid/connection.ts`, `shared-events.ts`, `promise/{api,media}.ts`.
- `packages/gui-plugins/src/renderer.ts`.
- `packages/session-ui/src/timeline/*`, `timeline-next/*`.

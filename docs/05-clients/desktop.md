# Desktop (Electron)

## 1. Rôle

`packages/desktop` (`@opencode/desktop`, privé, 2.5.1) est la coquille **Electron** d'OpenCode :

- processus principal Effect ;
- preload `contextBridge` ;
- renderer Solid (l'app web) ;
- sidecar serveur ;
- hôte de plugins GUI ;
- packaging et mises à jour.

Dépendances majeures : Electron **44.9.1**, electron-vite 6.0.0-beta.1, electron-builder 26.15.7, `electron-updater`, `electron-log`, `lighthouse`, `ffi-rs`, `@lydell/node-pty`.

## 2. Arborescence

| Dossier | Contenu |
| --- | --- |
| `src/main/` | processus principal : `deep-links`, `diagnostics`, `files`, `ipc-handlers`, `lifecycle`, `native`, `notifications`, `plugin`, `service`, `storage`, `windows` |
| `src/preload/index.ts` | pont `contextBridge` |
| `src/renderer/` | coquille Solid (`index.tsx`, `desktop-app.tsx`), onboarding, démarrage, routeur de fenêtre, plateforme, pont de plugins |
| `src/shared/` | contrats IPC (`ipc-rpc.ts`, `ipc-transport.ts`, `window-bootstrap.ts`, `deep-links.ts`) |

## 3. Démarrage

`src/main/index.ts` :

1. imports de lifecycle ;
2. `configureApplication()` ;
3. `acquireApplicationLock()` (mono-instance) ;
4. capture des liens de lancement ;
5. enregistrement du schéma renderer ;
6. `app.whenReady()` ;
7. handler de snapshot de stockage ;
8. `createEarlyWindow()` ;
9. sonde du sidecar ;
10. attente du burst d'assets ;
11. import dynamique de `./desktop`.

Ce délai évite que l'évaluation du bundle principal retarde le premier paint.

`src/main/desktop.ts` compose :

`Ipc.layer`, `BackgroundService.layer`, `DesktopCli.layer`, `DesktopInitialization.layer`, `ApplicationLifecycle.layer`, `NodeFileSystem`, `NodePath`.

Il enregistre les handlers IPC, démarre l'hôte de plugins en fork scoped, restaure les fenêtres, installe le menu, lance le crash reporter et le menu contextuel après un délai.

## 4. Cycle de vie

`src/main/lifecycle/machine.ts` modélise :

- `running` ;
- `suspending` ;
- `handing-off` ;
- `stopping`.

Un `Handoff` s'exécute après l'arrêt des autres plugins. Il permet de transmettre les terminaux persistants à un nouveau processus.

## 5. IPC

Contrat : `src/shared/ipc-rpc.ts`.

`DesktopRpcs` fusionne :

- `AppRpcs` ;
- `StorageRpcs` ;
- `FileRpcs` ;
- `WindowRpcs` ;
- `MenuRpcs` ;
- `EventRpcs` ;
- `PluginRpcs`.

Transport : `MessagePort` nommé **`desktop-rpc-port`** (`ipc-transport.ts`).

Le preload expose `window.electron` :

- `windowID` ;
- `bootstrap` ;
- `storageSnapshot` ;
- `plugins` ;
- `getPathForFile`.

Le renderer utilise `ipc-client.ts` et `api.ts` pour des appels typés. `renderer/plugins.ts` maintient le pont de plugins.

Les plugins ont un contrat dédié (`shared/ipc-rpc/plugins.ts`) avec des codes d'erreur `unavailable`, `method`, `input`, `output`, `failed`, `notFound`, `builtin`.

## 6. Fenêtres et protocole

Le renderer n'est pas chargé depuis `file://` mais depuis le schéma privilégié **`oc://renderer`**.

`windows/scheme.ts` et `windows/protocol.ts` :

- vérifient l'hôte ;
- résolvent le chemin sous `rendererRoot` ;
- refusent toute sortie de répertoire (`path.relative`) ;
- servent via `net.fetch` ;
- supportent `Range` ;
- ajoutent `Document-Policy`.

## 7. Sécurité

`windows/security.ts` :

- permissions limitées à `clipboard-sanitized-write` et `notifications`, plus `media` audio en frame principale ;
- `setWindowOpenHandler` refuse toute nouvelle fenêtre et délègue les URLs à `openExternalURL` ;
- `will-navigate` empêche la navigation hors renderer ;
- `receivesPluginPort` n'autorise le port plugins que pour le document principal ;
- `webRequest.onBeforeSendHeaders` ajoute `Authorization` du sidecar **uniquement** pour la frame renderer de premier niveau.

Les credentials restent dans le processus main (`service/sidecar-credentials.ts`) ; le renderer ne reçoit que l'origine (`ready()`), jamais le mot de passe.

## 8. Sidecar

- le CLI est lancé comme sidecar ;
- readiness via un pipe ;
- mot de passe généré et gardé côté main ;
- requêtes injectées avec Basic ;
- arrêt propre à la fermeture ;
- handoff des PTY persistants.

## 9. Deep links

Schéma **`opencode://`** (`main/deep-links/index.ts`) :

- liens mis en file jusqu'à ce qu'un renderer les prenne ;
- un lien de retour Console ne ramène que la fenêtre concernée ;
- validation avant ouverture.

## 10. Hôte de plugins

`main/plugin/host.ts` :

1. liste les plugins du sidecar ;
2. filtre ceux qui exposent `features.gui` ;
3. lit leur bundle via `client.plugin.gui({ id })` ;
4. évalue l'entrée main ;
5. diffuse aux fenêtres les bundles et les `MenubarItem` ;
6. réserve les IDs des builtins ;
7. suit les plugins sans GUI, ceux avec `./tui`, et ceux dont `os` exclut la plateforme.

Un bundle GUI est évalué par `new Function` : **pas de sandbox**. Un plugin `main` a les privilèges du processus main.

## 11. Build

`electron.vite.config.ts` :

- main en ESM ;
- preload en CJS (`index.cjs`) ;
- renderer Solid avec regroupement du graphe initial dans un chunk `app` ;
- externalisation d'Effect et de dépendances natives.

`packages/desktop/script/build.ts` :

- copie icônes/métadonnées ;
- récupère le CLI depuis `../cli/dist` ou le télécharge (dev/beta) ;
- refuse un build prod sans CLI local ;
- `electron-vite build` ;
- vérifie les bundles.

`script/pack.ts` :

- electron-builder vers `dist/desktop` ;
- macOS `.app` tar ;
- Windows application décompressée ou NSIS ;
- Linux AppImage/deb/rpm.

## 12. Packaging et fuses

`electron-builder.config.ts` :

- chiffrement des cookies via le trousseau OS ;
- `runAsNode: false` ;
- `enableNodeCliInspectArguments` seulement en beta ;
- re-signature ad hoc des builds macOS non signés ;
- schéma `opencode` déclaré ;
- CLI copié dans `resources/` ;
- feeds de mise à jour séparés par canal.

## 13. Mises à jour

`electron-updater` + plugin builtin `updater` :

- vérification par canal ;
- notification ;
- téléchargement ;
- installation au redémarrage ;
- `InstallationEvent.UpdateAvailable`/`Updated` côté serveur pour les autres clients.

## 14. Diagnostics

- `electron-log` ;
- crash reporter ;
- `diagnostics/` ;
- `lighthouse` pour le renderer ;
- options de debug.

## 15. Tests et distribution

- tests unitaires du main ;
- tests du protocole `oc://` ;
- tests de sécurité des fenêtres ;
- builds par plateforme ;
- publication via le workflow desktop.

## 16. Fichiers de référence

- `packages/desktop/src/main/index.ts`, `desktop.ts`, `lifecycle/machine.ts`.
- `src/shared/ipc-rpc.ts`, `ipc-transport.ts`.
- `src/main/windows/{scheme,protocol,security}.ts`.
- `src/main/service/sidecar-credentials.ts`.
- `src/main/plugin/host.ts`.
- `src/renderer/ipc-client.ts`, `api.ts`, `plugins.ts`.
- `electron.vite.config.ts`, `packages/desktop/script/build.ts`, `script/pack.ts`, `electron-builder.config.ts`.

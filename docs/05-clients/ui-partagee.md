# UI partagée, thèmes et rendu de session

## 1. `@opencode/ui`

Bibliothèque de composants Solid réutilisables par l'app, le desktop, la TUI (parties web) et le site.

Arborescence :

- `actions/` : button, icon-button, split-button ;
- `data-display/` : accordion, avatar, badge, diff-changes, keybind, line-comment, project-avatar ;
- `feedback/` : activity-ring, loader, progress-circle, toast ;
- `forms/` : checkbox, field, inline-input, radio, redirect-paste, search-list, select, switch, textarea, text-input ;
- `overlays/` : dialog ;
- `layout/` : divider, surface, etc. ;
- `components/` : app-icons, file-icons, provider-icons ;
- `assets/` : polices, icônes, images, sons ;
- `context/` : thème, i18n, motion ;
- `motion-tuning.ts` et réglages.

Chaque composant est exporté par sous-chemin (`@opencode/ui/button`, etc.), ce qui permet un tree-shaking fin. Les styles Tailwind sont partagés.

### Thème

`ThemeProvider` (dans `ui`) :

- résout les tokens de surface, texte, bordure, accent ;
- applique le thème clair/sombre/système ;
- fournit les styles de syntaxe ;
- instrumente les performances ;
- supporte les thèmes V2 et la migration V1.

L'app utilise `src/settings/appearance/theme-picker.tsx` ; la TUI a son propre `packages/theme`.

## 2. `@opencode/theme` (TUI)

`packages/theme/src/tui/` :

- `schema.ts` : schéma d'un thème TUI ;
- `resolve.ts` : résolution des tokens ;
- `color.ts` : conversions et contraste ;
- `syntax.ts` : styles de syntaxe ;
- `expand.ts` : expansion des variables ;
- `select.ts` : sélection ;
- `v1.ts` et `v1-migrate*.ts` : compatibilité V1.

Exports : `@opencode/theme/tui`, `@opencode/theme/tui/v1`.

Les thèmes de la TUI vivent dans `packages/tui/src/theme/` (assets JSON + thèmes V2). La règle est de choisir un token **sémantique**, pas une couleur brute.

## 3. `@opencode/session-ui`

Rendu partagé des sessions entre l'app web et le desktop.

| Dossier | Rôle |
| --- | --- |
| `timeline/` | timeline historique : projection, détail, rows, outils |
| `timeline-next/` | nouvelle timeline : projection, outils, lab, snapshots |
| `message/` | message courant |
| `components/` | basic-tool, dock-prompt, file, file-media, file-search, copy |
| `tools/` | rendu des outils |
| `media/` | images, vidéos, PDF |
| `sources/` | citations et sources |
| `pierre/` | intégration `@pierre/diffs`/`highlights` |
| `v2/` | composants V2 |
| `lab/` | laboratoire, snapshots Code Mode |
| `context/` | contexte de session |

Exports : `./timeline/projection`, `./timeline/detail`, `./timeline/row`, `./timeline`, `./timeline-next`, `./actions`, `./document`, `./message`, etc.

### Projection

La timeline ne rend pas les événements bruts : elle projette l'état de session en **rows** :

- messages ;
- groupes (raisonnement, exploration, activité, instructions) ;
- outils ;
- diffs ;
- compaction ;
- scripts Code Mode.

`timeline-next` ajoute une projection plus plate et des vues spécialisées. Les snapshots de test figent les sorties.

### Rendu des outils

`tools/` et `timeline-next/tools/` choisissent un composant par outil :

- read/write/edit/patch : diff ou fichier ;
- shell : commande + sortie ;
- subagent : session enfant ;
- MCP : nom du serveur ;
- image/vidéo : média ;
- Code Mode : script + appels.

Un outil inconnu a un rendu générique (nom, input, résultat).

### Médias

`media/` gère :

- images (vignettes, zoom) ;
- vidéos ;
- PDF ;
- limites (`MAX_MEDIA_BYTES = 256 Mio` côté app) ;
- références `media:<hash>`.

## 4. `@opencode/latex`

- `src/parser.ts` : parseur LaTeX ;
- `src/render.ts` : rendu ;
- `src/symbols.ts` : symboles ;
- `src/plugin.ts` : plugin Markdown ;
- `src/markdown.ts` : intégration.

Utilisé par la TUI (plugin Latex) et l'app pour les formules.

## 5. `@opencode/merman`

- `detect.ts` : détection des blocs Mermaid ;
- `markdown.ts` : plugin Markdown ;
- `palette.ts` : couleurs ;
- `diagnostics.ts` : erreurs ;
- `plugin.ts` : intégration.

Rendu Mermaid dans les messages.

## 6. `@opencode/patchmark`

Rendu de patches/diffs en Markdown :

- parseur ;
- rendu GFM ;
- fuzz et tests différentiels ;
- `test/gfm-spec.json`.

Utilisé pour afficher les diffs dans les messages.

## 7. `@opencode/nav-menus`

Menus de navigation partagés :

- `src/index.ts` ;
- `src/brand.ts` ;
- `nav-menus.css` ;
- tests happy-dom.

Utilisé par le site et les surfaces de navigation.

## 8. `@opencode/locale`

Petites utilités de locale (nombres, dates, pluriels) partagées hors de l'i18n de l'app.

## 9. `packages/lab`

Laboratoire de composants :

- `src/lab.tsx` ;
- `src/providers.tsx` ;
- `src/plugin.tsx` ;
- routes DEV/beta.

Ce n'est pas une surface produit.

## 10. `@opencode/http-recorder`

Enregistrement/replay HTTP pour les tests :

- cassettes ;
- redaction ;
- WebSocket ;
- options.

Permet de tester les providers sans réseau.

## 11. `@opencode/httpapi-codegen`

Génération de code à partir d'une `HttpApi` Effect :

- `src/index.ts` ;
- fixtures ;
- consommation générée ;
- tests.

Utilisé pour le client typé et les SDK.

## 12. `@opencode/script`

Utilitaires de build/release :

- `src/pack.ts` ;
- `src/highlights.ts` ;
- `package.json` ;
- tests.

## 13. `packages/data/*`

`@opencode/data-core`, `data-server`, `data-app` :

- modèles et migrations Drizzle ;
- serveur de données ;
- UI de données ;
- synchronisation R2/SQLite.

C'est un produit data séparé, pas le runtime OpenCode.

## 14. Invariants

1. Un composant partagé ne dépend pas de Core/Server.
2. Un thème utilise des tokens sémantiques.
3. La timeline projette, elle ne parse pas les événements bruts.
4. Un média est référencé par hash, pas dupliqué.
5. Un rendu d'outil inconnu reste lisible.
6. Les packages de rendu sont testés par snapshots.

## 15. Fichiers de référence

- `packages/ui/src/`, `package.json`.
- `packages/theme/src/tui/`.
- `packages/session-ui/src/timeline/`, `timeline-next/`, `tools/`, `media/`.
- `packages/latex/src/`, `merman/src/`, `patchmark/src/`, `nav-menus/src/`, `locale/src/`.
- `packages/lab/`, `packages/http-recorder/src/`, `packages/httpapi-codegen/src/`, `packages/script/src/`.
- `packages/data/{core,server,app}/`.

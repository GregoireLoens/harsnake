# Référence des packages

> Versions observées dans le checkout 2.5.1. Les packages `private` ne sont pas publiés sur npm.

## Packages OpenCode

| Package | Chemin | Version | Public | Rôle |
| --- | --- | --- | --- | --- |
| `@opencode/schema` | `packages/schema` | 2.5.1 | oui | contrats Effect Schema, événements, identifiants |
| `@opencode/ai` | `packages/ai` | 2.5.1 | oui | abstraction providers, protocoles, streaming, outils |
| `@opencode/codemode` | `packages/codemode` | 2.5.1 | oui | runtime Code Mode (REPL, exécution) |
| `@opencode/protocol` | `packages/protocol` | 2.5.1 | oui | description HTTP, OpenAPI, client typé |
| `@opencode/client` | `packages/client` | 2.5.1 | oui | client HTTP/SSE/RPC, service local, Solid |
| `@opencode/core` | `packages/core` | 2.5.1 | oui | runtime : sessions, outils, providers, MCP, jobs… |
| `@opencode/server` | `packages/server` | 2.5.1 | oui | serveur HTTP, auth, SSE/WS, handlers |
| `@opencode/sdk` | `packages/sdk` | 2.5.1 | oui | hôte embarqué (Promise/Effect/Workerd) |
| `@opencode/cli` | `packages/cli` | 2.5.1 | oui | CLI TypeScript, binaires |
| `@opencode/cli-rs` | `packages/cli-rs` | — | non | CLI Rust `opencode-native` (préversion) |
| `@opencode/plugin` | `packages/plugin` | 2.5.1 | oui | SDK plugins (Promise/Effect/GUI) |
| `@opencode/plugin-browser` | `packages/plugin-browser` | 2.5.1 | oui | plugin navigateur (outils serveur, RPC desktop) |
| `@opencode/simulation` | `packages/simulation` | 2.5.1 | oui | backend de simulation |
| `@opencode/util` | `packages/util` | 2.5.1 | oui | utilitaires (Effect, FS, processus, npm, observabilité) |
| `@opencode/theme` | `packages/theme` | 2.5.1 | oui | thèmes et tokens |
| `@opencode/ui` | `packages/ui` | 2.5.1 | oui | composants Solid partagés |
| `@opencode/session-ui` | `packages/session-ui` | 2.5.1 | non | rendu de session/timeline |
| `@opencode/app` | `packages/app` | 2.5.1 | oui | application web SolidJS |
| `@opencode/tui` | `packages/tui` | 2.5.1 | non | interface terminal OpenTUI |
| `@opencode/desktop` | `packages/desktop` | 2.5.1 | non | coquille Electron |
| `@opencode/gui-plugins` | `packages/gui-plugins` | 2.5.1 | non | 16 plugins GUI intégrés |
| `@opencode/latex` | `packages/latex` | 2.5.1 | non | rendu LaTeX |
| `@opencode/merman` | `packages/merman` | 2.5.1 | non | rendu Mermaid |
| `@opencode/patchmark` | `packages/patchmark` | 2.5.1 | non | rendu de patches |
| `@opencode/nav-menus` | `packages/nav-menus` | 2.5.1 | non | menus de navigation |
| `@opencode/locale` | `packages/locale` | 2.5.1 | non | locales |
| `@opencode/lab` | `packages/lab` | — | non | laboratoire de composants |
| `@opencode/httpapi-codegen` | `packages/httpapi-codegen` | 2.5.1 | non | génération de code HTTP API |
| `@opencode/http-recorder` | `packages/http-recorder` | 2.5.1 | oui | enregistrement/replay HTTP pour tests |
| `@opencode/script` | `packages/script` | — | oui | utilitaires de scripts/build |

## Plugins officiels

| Package | Chemin | Version | Rôle |
| --- | --- | --- | --- |
| `@opencode/plugin-cloudflare-artifacts` | `packages/plugins/cloudflare-artifacts` | 2.5.1 | provider d'artefacts Cloudflare |
| `@opencode/plugin-figma` | `packages/plugins/figma` | 2.5.1 | MCP Figma + skills |
| `@opencode/plugin-s3-artifacts` | `packages/plugins/s3-artifacts` | 2.5.1 | provider d'artefacts S3 |
| `@opencode/plugin-vercel-artifacts` | `packages/plugins/vercel-artifacts` | 2.5.1 | provider d'artefacts Vercel |

## Services

| Package | Chemin | Version | Rôle |
| --- | --- | --- | --- |
| `@opencode/data` | `packages/data` | — | modèles de données (app/core/server) |
| `@opencode/data-app` | `packages/data/app` | 2.5.1 | UI de données |
| `@opencode/data-core` | `packages/data/core` | 2.5.1 | cœur de données |
| `@opencode/data-server` | `packages/data/server` | 2.5.1 | serveur de données |
| `@opencode/files` | `services/files` | — | service de fichiers |
| `@opencode/legacy` | `services/legacy` | — | compatibilité V1 |
| `@opencode/site` | `services/site` | — | site de documentation |
| `@opencode/update` | `services/update` | 2.5.1 | service de mise à jour |

## Dépendances structurantes

| Dépendance | Version | Usage |
| --- | --- | --- |
| `effect` | 4.1.0 | runtime, services, schémas, HTTP, SQL |
| `@effect/platform-node` | 4.1.0 | Node |
| `@effect/sql-sqlite-bun`/`node` | 4.1.0 | SQLite |
| `drizzle-orm` | 1.0.0-rc.5 | ORM |
| `solid-js` | 1.9.17 | UI |
| `@solidjs/router` | 1.0.0 | routage |
| `@solidjs/start` | 2.1.0 | site |
| `vite` | 7.3.7 | build web |
| `@opentui/core`/`keymap`/`solid` | 0.9.13 | TUI |
| `electron` | 44.9.1 | desktop |
| `@lydell/node-pty` | 1.2.0-beta.12 | PTY |
| `hono` | 4.13.13 | HTTP (périphérie) |
| `zod` | 4.6.7 | validation (périphérie) |
| `shiki` | 4.4.3 | coloration |
| `marked` | 18.0.11 | Markdown |
| `luxon` | 3.6.1 | dates |

## Langages et outils

- **TypeScript** 6 natif (`@typescript/typescript6`) + TS 7 beta pour le typecheck natif ;
- **Bun** 1.4.4 ;
- **Rust** (cli-rs, process-daemon) ;
- **SolidJS** (app, desktop, tui, ui, session-ui) ;
- **Effect** 4.1 ;
- **SQLite** + Drizzle.

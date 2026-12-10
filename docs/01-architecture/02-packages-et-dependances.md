# Packages et dépendances

## 1. Règles de dépendance

Le dépôt impose une direction stricte, rappelée dans `AGENTS.md` :

```text
Schema ─────────────► Core ─────────────► Server
   │                    │                    ▲
   └──────► Protocol ◄──┘                    │
                  │                          │
                  └──────► Client ───────────┘ (jamais Core/Server)
                                  │
                                  ▼
                                 SDK
```

- **Schema** ne dépend d'aucun runtime.
- **Core** et **Protocol** peuvent dépendre de Schema, mais pas l'un de l'autre.
- **Server** dépend de Core et Protocol.
- **Client** peut dépendre de Schema et Protocol, **jamais** de Core ou Server.
- **SDK** compose Client, Core et Server.
- Toute modification de l'API publique impose `bun run generate` dans `packages/client` : les fichiers générés ne se modifient pas à la main.

## 2. Inventaire des packages

| Package | Chemin | Rôle |
| --- | --- | --- |
| `@opencode/schema` | `packages/schema` | Contrats Effect Schema : événements, session, config, outils, permissions, providers, modèles, protocole de messages |
| `@opencode/ai` | `packages/ai` | API IA unifiée (texte, image, vidéo, voix, embeddings), providers, streaming, outils |
| `@opencode/core` | `packages/core` | Runtime : Location/Instance, Session, Runner, Tool, Permission, MCP, Plugin, Code Mode, FS, jobs, artefacts |
| `@opencode/codemode` | `packages/codemode` | Runtime TypeScript confiné pour Code Mode (REPL, sandbox, valeurs) |
| `@opencode/protocol` | `packages/protocol` | Définition déclarative de l'API HTTP (44 fichiers de groupes, 33 groupes montés) et middlewares |
| `@opencode/server` | `packages/server` | Assemblage du serveur Effect, handlers, auth, SSE/WS, service local |
| `@opencode/client` | `packages/client` | Client HTTP/SSE généré, transports, reconnexion, service discovery |
| `@opencode/sdk` | `packages/sdk` | SDK public composant Client/Core/Server, helpers, docs |
| `@opencode/plugin` | `packages/plugin` | SDK plugin : API Effect, Promise, GUI, TUI, RPC, hooks, storage |
| `@opencode/plugin-browser` | `packages/plugin-browser` | Plugin navigateur : tunnels, outils de navigation, streaming |
| `@opencode/util` | `packages/util` | Utilitaires partagés : FS, process, retry, glob, npm, observabilité, paths |
| `@opencode/cli` | `packages/cli` | CLI `opencode`/`opencode2` : commandes, ACP, service, run headless |
| `@opencode/tui` | `packages/tui` | Interface terminal SolidJS/OpenTUI |
| `@opencode/app` | `packages/app` | Application web SPA SolidJS + Vite |
| `@opencode/desktop` | `packages/desktop` | Application desktop Electron |
| `@opencode/ui` | `packages/ui` | Design system web (composants, thème, icônes) |
| `@opencode/session-ui` | `packages/session-ui` | Composants partagés de session (timeline, messages, outils, médias) |
| `@opencode/gui-plugins` | `packages/gui-plugins` | Hôte et catalogue de plugins GUI |
| `@opencode/theme` | `packages/theme` | Tokens et résolution de thème pour la TUI |
| `@opencode/locale` | `packages/locale` | Utilitaires de locale (nombres, dates, pluriels) |
| `@opencode/latex` | `packages/latex` | Rendu LaTeX (inline, layout, Markdown) |
| `@opencode/merman` | `packages/merman` | Rendu Mermaid (flowchart, séquence, Gantt, Git graph, timeline) |
| `@opencode/patchmark` | `packages/patchmark` | Parsing/streaming de texte patché et rendu incrémental |
| `@opencode/nav-menus` | `packages/nav-menus` | Menus de navigation et marque |
| `@opencode/lab` | `packages/lab` | Laboratoire de composants et pages de test visuel |
| `@opencode/simulation` | `packages/simulation` | Harnais de simulation backend/frontend |
| `@opencode/httpapi-codegen` | `packages/httpapi-codegen` | Génération de clients depuis Effect HttpApi |
| `@opencode/http-recorder` | `packages/http-recorder` | Enregistrement/rejeu HTTP et WebSocket (cassettes) |
| `@opencode/script` | `packages/script` | Scripts de packaging et de highlights |
| `@opencode/cli-rs` | `packages/cli-rs` | Client Rust : TUI, ACP, drive, parité avec la CLI TS |
| `@opencode/process-daemon` | `packages/process-daemon` | Démon Rust de processus persistants et PTY |
| `@opencode/pty` | `packages/process-daemon/npm` | Wrapper npm du démon PTY |
| `@opencode/data`, `data-app`, `data-core`, `data-server` | `packages/data` | Site et backend de statistiques publiques |
| `@opencode/plugin-cloudflare-artifacts` | `packages/plugins/cloudflare-artifacts` | Publication d'artefacts sur Cloudflare (D1/KV/R2/Cron) |
| `@opencode/plugin-figma` | `packages/plugins/figma` | Intégration MCP Figma + skills officiels |
| `@opencode/plugin-s3-artifacts` | `packages/plugins/s3-artifacts` | Publication d'artefacts sur S3 |
| `@opencode/plugin-vercel-artifacts` | `packages/plugins/vercel-artifacts` | Publication d'artefacts sur Vercel |
| `@opencode/files`, `@opencode/legacy`, `@opencode/site`, `@opencode/update` | `services/*` | Workers Cloudflare : fichiers publics, legacy, site, mises à jour |

> `packages/identity` ne contient que des assets de marque, pas de code. Les dossiers `packages/data/packages/*` sans `package.json` ne sont pas des packages publiés.

## 3. Dépendances internes notables

### Core

`packages/core/package.json` dépend de :

- `@opencode/ai`, `@opencode/schema`, `@opencode/codemode`, `@opencode/util` ;
- `@opencode/plugin` (types de plugins et hooks) ;
- `effect`, `drizzle-orm`, `@effect/sql-sqlite-*` ;
- des intégrations système : `node-pty`/`bun-pty`, `@parcel/watcher`, `which`, `undici`, et l'appel à Git via processus.

Le graphe d'instances est dans `packages/core/src/instance.ts`. Les nœuds sont déclarés avec `LayerNode`/`makeLocationNode`, ce qui permet de remplacer un service dans les tests ou dans un hôte.

### Server

`packages/server` dépend de Core, Protocol, Schema, Client (pour certains contrats), Effect Platform. Il expose :

- `src/api.ts` : construction de l'API HTTP ;
- `src/routes.ts` : composition des groupes et services ;
- `src/handlers/*` : handlers par groupe ;
- `src/middleware/*` : auth, Location, Session, erreurs ;
- `src/service-status.ts` : statut du service local.

### Client

`packages/client` contient :

- `src/contract.ts` : types de contrat partagés ;
- `src/promise` et `src/effect` : deux surfaces de client ;
- `src/service.ts`, `src/service-probe.ts`, `src/service-contender.ts` : découverte et élection du service local ;
- `src/solid` : bindings SolidJS ;
- du code généré depuis Protocol.

### CLI

`packages/cli` dépend de Client, SDK, TUI, Plugin, Core (uniquement pour certains helpers de dev/type), Protocol. Le binaire réel est `bin/opencode.cjs` / `bin/opencode2.cjs`.

### CLI Rust

`packages/cli-rs` est un workspace Cargo avec de nombreux crates :

| Crate | Rôle |
| --- | --- |
| `crates/cli` | Parsing des commandes, point d'entrée |
| `crates/tui` | TUI Rust |
| `crates/acp` | Agent Client Protocol |
| `crates/api`, `crates/api-types` | Client HTTP et types |
| `crates/drive` | Mode « drive » (pilotage) |
| `crates/local`, `crates/service` | Serveur local et gestion de service |
| `crates/plugin`, `crates/plugin-abi` | Plugins et ABI |
| `crates/store` | Stockage local |
| `crates/ui`, `crates/util`, `crates/mini` | UI, utilitaires, runtime minimal |
| `crates/mermaid`, `crates/latex` | Rendus de diagrammes et LaTeX |
| `crates/parity` | Tests de parité avec la CLI TS |

## 4. Outillage du monorepo

- **Bun** 1.4.4, workspaces + catalogue de versions (`package.json` racine).
- **Turbo** pour les tâches `typecheck`, `build`, etc.
- **Effect** 4.1.0 comme socle runtime.
- **Drizzle ORM** 1.0.0-rc et SQLite (Bun/Node/Workerd).
- **SolidJS** 1.9 et **Vite** 7 pour le web (SPA, pas SolidStart) ; **SolidStart** 2.1 sert au site `services/site`.
- **OpenTUI** 0.9 pour le terminal.
- **Electron** pour le desktop.
- **Oxlint** + **ast-grep** pour le lint (règles anti-slop, patterns Effect, taille des dialogs).
- **TypeScript 6/7 native** : `bun check` en local, `tsc` natif en CI.
- **Playwright** pour les tests E2E de l'app et les tests de composants.

## 5. Code généré

Trois générateurs structurent le dépôt :

1. **Client SDK** : `packages/client/script/generate.ts` lit Protocol et produit le client typé. Toute route ajoutée doit être suivie de `bun run generate`.
2. **httpapi-codegen** : bibliothèque générique utilisée par le client et par d'autres consommateurs.
3. **Migrations Drizzle** : `packages/core/src/database/migration.gen.ts` et `schema.gen.ts` sont générés à partir des migrations.

Les tests `packages/protocol/test/experimental-identifiers.test.ts` vérifient la cohérence entre chemins `/api/experimental/<group>` et identifiants `experimental.<group>.<method>`.

## 6. cartographie des responsabilités

| Préoccupation | Où elle vit |
| --- | --- |
| Contrats de données | `packages/schema` |
| Appels modèles | `packages/ai` |
| Orchestration agent | `packages/core/src/session` |
| Registre d'outils | `packages/core/src/tool.ts` + `tool/plugin` |
| Permissions | `packages/core/src/permission.ts` + `permission/policy.ts` |
| Config | `packages/core/src/config.ts` + `packages/schema/src/config` |
| MCP | `packages/core/src/mcp` |
| Plugins | `packages/core/src/plugin` + `packages/plugin` |
| Code Mode | `packages/core/src/codemode` + `packages/codemode` |
| Stockage | `packages/core/src/database` |
| API HTTP | `packages/protocol/src/groups` |
| Serveur | `packages/server/src` |
| Client | `packages/client/src` |
| TUI | `packages/tui/src` |
| Web | `packages/app/src` |
| Desktop | `packages/desktop/src` |

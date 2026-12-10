# Build

## 1. Monorepo

- gestionnaire : **Bun 1.4.4** (`packageManager`) ;
- workspaces : `packages/*`, `packages/plugins/*`, `services/*`, `packages/data/*` ;
- orchestrateur : **Turborepo** (`turbo.json`) ;
- TypeScript : `typescript@npm:@typescript/typescript6@6.0.2` (Typescript 6 natif) + `@typescript/native` (TS 7 beta) ;
- pas de build pour les bibliothèques : elles exportent leurs **sources** (`exports` vers `src/`), ce qui accélère le développement et les tests.

## 2. Scripts racine

| Script | Effet |
| --- | --- |
| `bun run dev` | CLI en mode dev (`packages/cli/src/index.ts`) |
| `bun run dev:live` | TUI dev contre le service managé |
| `bun run dev:vite` | CLI + Vite (web) |
| `bun run dev:desktop` | Electron |
| `bun run dev:web` | app web |
| `bun run dev:site` | site |
| `bun run lint` | oxlint + ast-grep + docs SDK + greys |
| `bun run typecheck` | turbo typecheck |
| `bun run typecheck:tsc` | TypeScript officiel |
| `bun run check` | lint + typecheck |
| `bun run pack` | packaging npm/archives |
| `bun test` | interdit à la racine (tests par package) |

`bunfig.toml` :

- `exact = true` : versions exactes ;
- `minimumReleaseAge = 259200` (3 jours) pour éviter une release npm compromise ;
- exceptions pour les packages internes/natifs.

## 3. Build d'un package

La plupart des packages n'ont pas de build : ils publient `src/`. Les exceptions :

- `packages/cli` : bundle Bun + binaires natifs ;
- `packages/server` : build Node/workerd ;
- `packages/sdk` : `tsc` + `Bun.build` ;
- `packages/protocol` : `tsc` + OpenAPI ;
- `packages/client` : génération + build ;
- `packages/desktop` : electron-vite ;
- `packages/app` : Vite ;
- `packages/tui` : bundle Bun ;
- `packages/plugin-browser` : `tsc` ;
- `packages/plugins/*` : pas de build (TS direct).

## 4. CLI

Le CLI est compilé en binaire Bun pour chaque plateforme :

- architectures : x64, arm64 ;
- variantes : baseline, musl, AVX2 ;
- `script/native-arch.ts` vérifie que **tous** les images natives embarquées (y compris les bibliothèques) ciblent l'architecture attendue. Un binaire ARM64 Windows avec une DLL x64 a déjà cassé le terminal (2.0.27).
- wrappers `opencode.cjs`/`opencode2.cjs` résolvent le bon binaire.

## 5. Serveur et Workerd

- `bun build src/workerd.ts --conditions=workerd --target=node` ;
- les imports Workerd sont résolus par la condition `workerd` ;
- `check-test` vérifie le build Node et le service compilé.

## 6. App web et desktop

### Web

`packages/app` :

- Vite 7 + `vite-plugin-solid` ;
- Tailwind 4 ;
- PWA (`vite.pwa.ts`) ;
- Sentry optionnel ;
- `baseRouter` pour le base path.

### Desktop

`packages/desktop` :

- electron-vite ;
- main ESM, preload CJS, renderer Solid ;
- chunk `app` pour le graphe initial ;
- externalisation d'Effect et des natives ;
- `packages/desktop/script/build.ts` puis `packages/desktop/script/pack.ts`.

## 7. TUI

`packages/tui` :

- bundle Bun ;
- OpenTUI (`@opentui/core`, `keymap`, `solid`) ;
- assets de thèmes copiés ;
- build vérifié par le script du package.

## 8. Génération

| Générateur | Commande | Sortie |
| --- | --- | --- |
| client | `packages/client/script/generate.ts` | `packages/client/src/*/generated/` |
| OpenAPI | `packages/protocol/script/generate-openapi.ts` | `packages/protocol/openapi.json` |
| API skill | `@opencode/core generate:api-skill` | skill générée |
| migrations | Drizzle | `database/migration/` |
| schéma | Drizzle | `schema.gen.ts` |

`check:generated` échoue si un fichier généré est périmé.

## 9. Lint et conventions

- **oxlint** ;
- **ast-grep** : règles Effect, GUI plugins, tailles de dialogue ;
- `script/sdk-docs.ts` : vérifie les JSDoc du SDK GUI ;
- `script/check-greys.ts` : vérifie les couleurs grises ;
- `lint:changed` : ne lint que les fichiers modifiés ;
- `lint:effect-patterns` et `lint:effect-simplifications` : conventions Effect.

## 10. CI

Workflows principaux :

- `check.yml` : lint/typecheck ;
- `check-test.yml` : tests unitaires, build, e2e, composants ;
- `check-cli-rs.yml`, `check-process-daemon.yml`, `check-nix.yml`, `check-docs.yml` ;
- `release.yml`, `nightly-beta.yml`, `release-cli-rs.yml`, `release-process-daemon.yml` ;
- `deploy.yml`, `deploy-site.yml`, `deploy-files.yml`, `deploy-update.yml` ;
- workflows de triage.

`check-test` :

- tests unitaires par package ;
- vérification des packages packés (codemode, SDK workerd) ;
- génération client/OpenAPI ;
- build Linux/Windows ;
- e2e Playwright ;
- tests de composants ;
- service worker.

## 11. Reproductibilité

- versions exactes ;
- `bun.lock` ;
- `minimumReleaseAge` ;
- builds séparés de la signature (release) ;
- artefacts vérifiés avant publication.

## 12. Fichiers de référence

- `package.json`, `turbo.json`, `bunfig.toml`, `tsconfig*.json`.
- `script/pack.ts`, `script/release.ts`, `script/native-arch.ts`, `packages/client/script/generate.ts`, `packages/protocol/script/generate-openapi.ts`.
- `packages/*/script/build.ts`.
- `.github/workflows/`.

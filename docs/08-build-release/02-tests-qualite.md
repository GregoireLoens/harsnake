# Tests et qualité

## 1. Philosophie

- tests unitaires par package avec `bun test` ;
- tests d'intégration avec un environnement isolé ;
- tests e2e navigateur avec Playwright ;
- tests de composants Solid ;
- tests de stabilité/performance ;
- lint et typecheck stricts ;
- pas de test à la racine (`bun test` y est volontairement interdit).

## 2. Isolation

`packages/core/script/test.ts` (utilisé par core, server, sdk, gui-plugins, cloudflare-artifacts) :

- crée un HOME temporaire ;
- redirige `XDG_*`, `TMPDIR`, `OPENCODE_CONFIG*` ;
- supprime les variables qui **fuient des credentials** (`leaksCredentials`) ;
- lance Bun avec `--only-failures --timeout=30000` ;
- shards : 3 max sur Unix, 2 sur Windows, si ≥ 100 fichiers ;
- propage SIGINT/SIGTERM aux enfants ;
- nettoie le répertoire temporaire.

Cette isolation évite qu'un test lise la config réelle, les credentials ou la base de l'utilisateur.

## 3. Tests par package

| Package | Script |
| --- | --- |
| `ai` | `bun test --timeout 30000 --only-failures` |
| `app` | `test:unit` + `test:browser` (happy-dom) |
| `client` | `bun test --timeout 5000` |
| `cli` | `bun test --parallel=2 --no-isolate` |
| `core` | `packages/core/script/test.ts` |
| `desktop` | `bun test` |
| `gui-plugins` | `packages/core/script/test.ts` |
| `protocol` | `bun test` |
| `schema` | `bun test` |
| `server` | `packages/core/script/test.ts` |
| `session-ui` | `bun test` + `test:components` Playwright |
| `tui` | `bun test --parallel=2 --no-isolate` |
| `ui` | `bun test src` |
| plugins | `packages/core/script/test.ts` ou `bun test` |

## 4. E2E

`check-test.yml` :

- build de production de l'app ;
- Playwright Chromium ;
- suites shardées ;
- tests de service worker (precache, upgrade) ;
- tests de composants session/app ;
- tests de stabilité.

Commandes :

```bash
bun --cwd packages/app test:e2e:built
bunx playwright test --config e2e/service-worker/playwright.config.ts
bun --cwd packages/session-ui test:components
bun --cwd packages/app test:components
```

## 5. Tests de composants

- Solid + happy-dom pour les unités ;
- Playwright pour les composants qui nécessitent un vrai layout ;
- préchargement `solid-jsx` et `happydom.ts` ;
- certains fichiers sont isolés pour éviter les fuites d'état.

## 6. Stabilité et performance

- `test:stability` ;
- benchmarks `perf/*.bench.ts` ;
- `@hona/strobe` pour la timeline ;
- `perf/transcript-resize.tsx` pour la TUI ;
- règles `AGENTS.md` : benchmark avant modification de session/timeline.

## 7. Lint

- `oxlint` ;
- `ast-grep` :
  - règles Effect (`lint:effect-patterns`, `lint:effect-simplifications`) ;
  - tailles de dialogue ;
  - plugins GUI ;
- `script/sdk-docs.ts` : JSDoc du SDK GUI ;
- `script/check-greys.ts` : couleurs grises ;
- `lint:changed` : uniquement les fichiers modifiés.

Les règles ast-grep ont leurs propres tests (`test:lint-rules`, `test:effect-simplification-rules`).

## 8. Typecheck

- `bun turbo typecheck` : check interne rapide ;
- `bun turbo typecheck:tsc` : TypeScript officiel ;
- `tsc -b` pour les déclarations de core ;
- CLI, SDK, Server, Simulation, TUI dépendent de core pour `typecheck:tsc`.

## 9. CI

`check.yml` : lint + typecheck.
`check-test.yml` :

1. détection des packages affectés ;
2. tests unitaires ;
3. vérification des packages packés (codemode, SDK workerd) ;
4. génération client/OpenAPI ;
5. build Linux/Windows ;
6. vérification du service compilé ;
7. e2e ;
8. composants ;
9. service worker.

Le job `verify` de `release.yml` réutilise `check-test` comme **gate** avant un release stable.

## 10. Conventions de test

1. Un test ne dépend pas du réseau sauf test `live` explicite.
2. Un test ne lit pas les credentials de l'utilisateur.
3. Un test nettoie ses fichiers.
4. Un test de machine à états couvre chaque transition.
5. Un test de permission couvre allow/deny/ask.
6. Un test de reprise simule un crash (claim sans terminal).
7. Un test de compaction vérifie que l'historique d'origine survit à un échec.

## 11. Debug

- `--only-failures` ;
- `--isolate` pour un fichier qui fuit ;
- `--reporter` ;
- logs structurés ;
- `bun test <fichier>` pour un test ciblé ;
- `OPENCODE_TEST_HOME` pour un HOME isolé manuel.

## 12. Fichiers de référence

- `packages/core/script/test.ts`.
- `packages/*/package.json` (scripts).
- `.github/workflows/check.yml`, `check-test.yml`.
- `packages/app/e2e/`, `test-browser/`, `packages/session-ui/playwright.components.config.ts`.
- `script/ast-grep/`, `script/sdk-docs.ts`, `script/check-greys.ts`.

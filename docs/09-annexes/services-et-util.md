# Services hébergés et utilitaires

## 1. `services/update`

Service de mise à jour (Cloudflare Worker + D1) :

- API `https://opencode.ai/update/api/<channel>/<artifact>/<distribution>?current=<version>` ;
- migrations D1 (`channel_rollout`, `artifact_rollout`, `artifact_minimum`) ;
- `jose` pour les JWT ;
- `semver` pour les comparaisons ;
- `yaml` pour les manifests ;
- tests `src/index.test.ts` ;
- déploiement `wrangler deploy`.

Il sert la version stable/最新 par canal et distribution (linux, darwin, windows, etc.).

## 2. `services/files`

Service de fichiers (Cloudflare Worker) :

- `wrangler.jsonc` ;
- `src/index.ts` ;
- README ;
- pas de dépendances runtime déclarées.

Il sert les fichiers publiés (téléchargements, assets) via le CDN.

## 3. `services/legacy`

Compatibilité V1 :

- `src/share.ts` : partage de session historique ;
- `src/github.ts` : intégration GitHub ;
- `src/api.ts` ;
- tests.

C'est une surface de transition, pas le runtime V2.

## 4. `services/site`

Site et documentation :

- Vite + SolidStart ;
- `content/` (docs CLI, V1, build, etc.) ;
- `textjs/` ;
- tests de routes, voice, logos.

La documentation utilisateur (TUI, CLI, SDK) y vit. Le corpus présent est une analyse du code, pas une copie du site.

## 5. `services/data`

Voir `packages/data/*` : modèles, serveur et UI de données. C'est un produit séparé.

## 6. `@opencode/util`

Utilitaires partagés par tout le monorepo :

| Domaine | Fichiers |
| --- | --- |
| temps/IDs | `uuid.ts`, `hash.ts` |
| texte | `text-boundary.ts`, `session-title-fallback.ts`, `session-mention.ts` |
| processus | `process.ts`, `process-signal.ts`, `teardown.ts`, `no-timeout-fetch.ts` |
| fichiers/chemins | `path.ts`, `fs-util`, `open.ts` |
| réseau | `npm.ts`, `npm-config.ts` |
| observabilité | `observability.ts`, `heap-snapshot.ts` |
| UI | `qr.ts` |
| divers | `record.ts`, `retry.ts`, `runtime-import.ts`, `session-turn.ts`, `patch.ts` |
| Effect | `effect/` (app-node, layer-node, keyed-mutex, flock) |

### Points notables

- `text-boundary.ts` : découpe de texte sans casser les grappes/emoji ;
- `session-mention.ts` : parsing des `@mentions` ;
- `session-title-fallback.ts` : titre par défaut ;
- `process-signal.ts` : signaux et codes de sortie ;
- `no-timeout-fetch.ts` : fetch sans timeout pour les longs streams ;
- `observability.ts` : logs/traces ;
- `effect/app-node.ts` : nœuds de graphe ;
- `effect/keyed-mutex.ts` : verrou par clé (bus).

## 7. `packages/identity`

Assets de marque (`mark.svg`, PNG 96/192/512, light) — pas un package runtime.

## 8. `packages/effect-drizzle-sqlite`

Exemples de migrations Drizzle ; le runtime SQLite est dans `packages/core/src/database/` et `@opencode/util`.

## 9. `packages/lab`

Laboratoire de composants, DEV/beta uniquement.

## 10. `packages/script`

Utilitaires de build/release (`pack.ts`, `highlights.ts`).

## 11. `packages/http-recorder`

Cassettes HTTP/WS pour tests, avec redaction.

## 12. `packages/httpapi-codegen`

Génération de code depuis `HttpApi`.

## 13. Rôle dans l'architecture

- **services hébergés** : périphérie, pas le runtime local ;
- **util** : dépendance basse de Core/Server/Clients ;
- **lab/http-recorder/httpapi-codegen/script** : outillage ;
- **data** : produit séparé.

## 14. Fichiers de référence

- `services/update/`, `services/files/`, `services/legacy/`, `services/site/`.
- `packages/util/src/`.
- `packages/identity/`.
- `packages/effect-drizzle-sqlite/`.
- `packages/lab/`, `packages/script/`, `packages/http-recorder/`, `packages/httpapi-codegen/`.
- `packages/data/{core,server,app}/`.

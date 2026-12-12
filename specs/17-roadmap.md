# 17 — Roadmap

## 1. Principe

Livrer d'abord un ACP qui marche avec Paseo, puis réduire le Core, puis optimiser les tokens. Ne pas commencer par les fonctionnalités optionnelles.

## 2. Phase 0 — Mesure et squelette (1–2 jours)

### Livrables

- dépôt `harsnake` avec `package.json`, `tsconfig`, `bunfig` ;
- `src/main.ts` : lecture stdin, écriture stdout, logs stderr ;
- `CoreHost` minimal avec base `:memory:` ;
- un test qui démarre/arrête le process ;
- un test qui vérifie stdout pur.

### Critères

- `harsnake acp` démarre et répond à `initialize` ;
- aucun port ouvert ;
- SIGTERM propre.

## 3. Phase 1 — ACP MVP (3–5 jours)

### Livrables

- transport NDJSON ;
- `initialize` ;
- `session/new` avec `cwd` ;
- `session/prompt` texte ;
- `session/cancel` ;
- `session/load` ;
- `session/close` ;
- permissions ACP ;
- un provider fake ;
- un provider OpenAI-compatible réel ;
- outil `read` ;
- outil `shell` via terminal ACP (fallback local) ;
- SQLite fichier ;
- logs.

### Critères

- Paseo crée une session et reçoit un stream ;
- un prompt simple fonctionne ;
- une permission est demandée ;
- un cancel fonctionne ;
- un load restaure l'historique ;
- une commande shell passe par `terminal/*` dans Paseo.

## 4. Phase 2 — Outils et sessions durables (3–5 jours)

### Livrables

- `write`, `edit`, `glob`, `grep` ;
- tool output store ;
- permissions locales ;
- compaction ;
- reprise après crash ;
- fork, list, resume, delete ;
- titre heuristique ;
- ledger tokens ;
- tests de crash.

### Critères

- un edit demande une permission ;
- un refus ne casse pas la session ;
- un kill -9 reprend ;
- une sortie de 1 Mo est stockée ;
- une compaction se déclenche.

## 5. Phase 3 — Modèles open source et tokens (3–5 jours)

### Livrables

- profils de modèles ;
- tokenizers ;
- budgets ;
- prompt système final ;
- cache ;
- MCP lazy ;
- skills index ;
- tests de tokens ;
- benchmarks sur 2–3 modèles.

### Critères

- un 32k tient ;
- un 128k ne gaspille pas ;
- les outils tiennent en < 1 500 tokens ;
- le ledger est fiable ;
- un modèle local fonctionne.

## 6. Phase 4 — MCP et sous-agents (3–5 jours)

### Livrables

- MCP stdio/http ;
- `mcp.list/describe/call` ;
- `task` ;
- sous-agent `explore` ;
- jobs ;
- reprise des sous-agents ;
- limites de profondeur.

### Critères

- 50 outils MCP ne gonflent pas le prompt ;
- un sous-agent retourne un résumé ;
- un sous-agent annulé ne bloque pas le parent.

## 7. Phase 5 — Lean Core (5–10 jours)

### Livrables

- suppression des modules Core inutilisés ;
- stubs supprimés ;
- graphe réduit ;
- binaire plus petit ;
- boot plus rapide ;
- tests de non-régression.

### Critères

- binaire < 80 Mo ;
- démarrage < 300 ms ;
- pas de dépendance UI/serveur ;
- toutes les fonctions MVP conservées.

État : le graphe Location lean et le patch Core sont implémentés et testés. La
suppression physique des modules Core du bundle (tree-shaking/fork complet) reste
ouverte et n'est pas nécessaire au comportement MVP.

## 8. Phase 6 — Extensions (optionnel)

- Code Mode (livré en mode full : `path`, `Bun`, REPL, derrière `codemode.enabled`) ;
- skills avancées ;
- `question` via ACP elicitation ;
- FS/terminal délégués au client ;
- websearch ;
- images ;
- multi-modèles ;
- plugins.

Chaque extension doit prouver son gain en tokens/qualité avant d'être activée par défaut.

## 9. Jalons

| Jalon | Date cible | Critère |
| --- | --- | --- |
| M0 | J+2 | `initialize` |
| M1 | J+7 | prompt + stream + read |
| M2 | J+12 | edit + permission + crash |
| M3 | J+17 | tokens + modèles locaux |
| M4 | J+22 | MCP + sous-agents |
| M5 | J+32 | Core lean |
| M6 | J+40 | extensions |

Les dates sont indicatives ; la qualité prime.

## 10. Risques

| Risque | Impact | Mitigation |
| --- | --- | --- |
| Core trop couplé au serveur | élevé | profil `core-full` + stubs, puis lean |
| ACP/Paseo diffère | élevé | tests e2e tôt |
| Tool calling faible des modèles locaux | élevé | peu d'outils, profils, tests |
| Compaction coûteuse | moyen | résumé court, pas de précompaction |
| MCP trop verbeux | moyen | lazy disclosure |
| Crash SQLite | moyen | WAL, transactions courtes, tests |
| Dette de migration Core | moyen | version épinglée, tests |
| Scope creep | élevé | non-buts, phases |

## 11. Définition de « done »

Une phase est terminée quand :

- les specs sont à jour ;
- les tests passent ;
- Paseo fonctionne ;
- les tokens sont mesurés ;
- la doc utilisateur minimale existe ;
- aucun secret n'est loggé.

## 12. Migration depuis OpenCode

### Réutiliser

- `packages/cli/src/acp/*` ;
- `packages/core/src/session/*` ;
- `packages/core/src/tool/*` ;
- `packages/core/src/permission/*` ;
- `packages/core/src/provider.ts`, `model.ts` ;
- `packages/ai/*` ;
- `packages/schema/*`.

### Ne pas réutiliser

- `server`, `protocol`, `client` ;
- `app`, `tui`, `desktop` ;
- `gui-plugins`, `session-ui`, `ui` ;
- `cli-rs`, `process-daemon`.

### Étapes

1. copier les contrats et le runner ;
2. remplacer le client HTTP par `HarnessClient` ;
3. remplacer les plugins d'outils par les outils Harsnake ;
4. supprimer les nœuds inutilisés ;
5. tester Paseo ;
6. optimiser.

## 13. Critères d'acceptation du roadmap

1. Chaque phase a un critère mesurable.
2. Aucune phase ne dépend d'une extension.
3. Le MVP tient en 2 semaines.
4. Le lean Core ne casse pas l'ACP.
5. Les risques sont suivis.
6. Les specs sont mises à jour à chaque décision.

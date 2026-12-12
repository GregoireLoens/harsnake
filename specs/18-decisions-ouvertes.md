# 18 — Décisions ouvertes

> Chaque question a une **valeur par défaut proposée**. On peut démarrer avec, puis trancher.

## 1. Produit

### Q-001 — Nom définitif

- Proposition : **Harsnake** (nom de travail).
- Impact : binaire, chemins, package, docs.
- À trancher avant la première release.

### Q-002 — Résolu : Apache-2.0

- Décision : Apache-2.0, cohérente avec `LICENSE` et Core.
- Impact : distribution, contributions.

### Q-003 — Distribution

- Proposition : binaire Bun + `npm`/`bun` global ; pas de desktop.
- À trancher : GitHub Releases, Homebrew, AUR ?

### Q-004 — Périmètre public

- Proposition : personnel d'abord, publié ensuite.
- Impact : docs, support, compatibilité.

## 2. ACP / Paseo

### Q-005 — Résolu : Paseo expose `terminal: true`, `fs: false` (ADR-001)

Vérifié dans Paseo 0.18.2 :

```js
BASE_ACP_CLIENT_CAPABILITIES = {
  fs: { readTextFile: false, writeTextFile: false },
  terminal: true,
}
```

Décision :

- shell via `terminal/*` par défaut ;
- FS local par défaut ;
- pas de démon PTY.
- Détail : `23-adr-001-paseo-capabilities.md`.

### Q-006 — Quelles méthodes ACP Paseo utilise-t-il réellement ?

- Proposition : implémenter tout le sous-ensemble listé en `03`.
- À vérifier : `list`, `fork`, `resume`, `close`, `delete`, `set_config_option`.
- Impact : surface à maintenir.

### Q-007 — Auth ACP

- Proposition : aucune (stdio de confiance).
- Impact : si un client distant est ajouté, il faudra un token.

### Q-008 — Images et PDF

- Proposition : images oui, PDF non au MVP.
- Impact : taille, tokens, providers.

### Q-009 — Elicitation / questions

- Proposition : `question` désactivé au MVP.
- Phase 2 : via `elicitation/form` si Paseo le supporte.

## 3. Modèles

### Q-010 — Modèles cibles initiaux

- Proposition : Qwen2.5-Coder, DeepSeek, GLM, Llama 3.3, Mistral.
- À confirmer : versions exactes et endpoints.

### Q-011 — Tokenizers

- Proposition : `qwen`, `deepseek`, `llama`, `glm`, `approx`.
- Impact : dépendances, taille, précision.

### Q-012 — Reasoning

- Proposition : ne jamais renvoyer le reasoning au modèle suivant, sauf si le profil l'exige.
- Impact : qualité vs tokens.

### Q-013 — Tool format

- Proposition : OpenAI JSON pour tous ; fallback JSON mode pour les modèles faibles.
- Impact : fiabilité.

### Q-014 — Modèle de compaction

- Proposition : même modèle, `maxOutput` bas ; option modèle dédié.
- Impact : coût, qualité.

## 4. Core

### Q-015 — Version de Core

- Proposition : épingler 2.5.1 au démarrage.
- Impact : migrations, compatibilité.

### Q-016 — Résolu : profil lean par patch Core

- Décision : `core.profile: "lean"` par défaut.
- `vendor/core-patch` ajoute `childReplacements` à `buildLocationServiceMap` et
  `AppNodeBuilder.build` ; les nœuds optionnels de Location sont remplacés par des mocks.
- Le profil `full` conserve le graphe complet.
- Reste ouvert : supprimer physiquement les modules du bundle Core.

### Q-017 — Résolu : shell via terminal ACP

- Paseo annonce `terminal: true`.
- `tools.shell.mode = "auto"` → terminal ACP.
- Fallback local `Bun.spawn` si absent ou forcé.
- Pas de `Shell` Core, pas de process-daemon.

### Q-018 — Snapshots

- Proposition : snapshots Git minimal pour revert ; sinon `git diff` via shell.
- Impact : sécurité, dépendance.

### Q-019 — MCP

- Proposition : outils seulement, stdio/http, lazy.
- Impact : fonctionnalités, tokens.

### Q-020 — Plugins

- Proposition : aucun plugin externe au MVP.
- Impact : extensibilité, surface.

## 5. Tokens

### Q-021 — Budget par défaut

- Proposition : `maxInput = context - output - 5%`.
- Impact : qualité vs coût.

### Q-022 — Seuil de compaction

- Proposition : 72 % / 85 %.
- Impact : latence, coût.

### Q-023 — Sortie d'outil

- Proposition : 6 000 caractères.
- Impact : qualité, tokens.

### Q-024 — MCP

- Proposition : index + `mcp.list/describe/call`.
- Impact : tokens, ergonomie.

### Q-025 — Titre

- Proposition : heuristique, zéro token.
- Impact : qualité des titres.

## 6. Sécurité

### Q-026 — Permissions par défaut

- Proposition : `read` allow, `edit` ask, `shell` ask, `external_directory` ask, secrets ask/deny.
- Impact : friction.

### Q-027 — Auto-approve

- Proposition : non par défaut.
- Impact : vitesse vs sécurité.

### Q-028 — Secrets

- Proposition : env + config 600, pas de keychain au MVP.
- Impact : simplicité.

### Q-029 — Réseau

- Proposition : pas de webfetch/websearch au MVP.
- Impact : surface.

## 7. Technique

### Q-030 — Framework

- Proposition : TypeScript + Bun + Effect (comme Core).
- Impact : compatibilité, taille.

### Q-031 — Base

- Proposition : SQLite unique, WAL, `$XDG_DATA_HOME/harsnake/harsnake.db`.
- Impact : sauvegarde, multi-process.

### Q-032 — Logs

- Proposition : stderr + fichier optionnel, JSON en debug.
- Impact : observabilité.

### Q-033 — Config

- Proposition : JSONC, global + projet.
- Impact : ergonomie.

### Q-034 — Windows

- Proposition : supporter plus tard ; Unix d'abord.
- Impact : shell, chemins, signaux.

### Q-035 — Résolu : e2e Paseo automatisé + harness fake

- `test/acp-paseo.test.ts` lance un daemon Paseo 0.18.2 réel.
- Le test est ignoré si Paseo 0.18.2 n'est pas installé.
- Les autres scénarios restent couverts par le harness ACP/fake provider.

## 8. Décisions déjà prises

| ID | Décision | Date |
| --- | --- | --- |
| D-001 | ACP seul protocole | 2026-12-10 |
| D-002 | Core + ACP, pas de serveur | 2026-12-10 |
| D-003 | Un process par agent | 2026-12-10 |
| D-004 | SQLite source de vérité | 2026-12-10 |
| D-005 | OpenAI-compatible d'abord | 2026-12-10 |
| D-006 | Budget tokens mesuré | 2026-12-10 |
| D-007 | UI/desktop/push/artefacts hors périmètre | 2026-12-10 |
| D-008 | Paseo gère workspaces/worktrees/terminaux | 2026-12-10 |
| D-009 | Plugins externes hors MVP | 2026-12-10 |
| D-010 | Code Mode/sous-agents en extension | 2026-12-10 |
| D-011 | Shell via terminal ACP quand disponible | 2026-12-10 |
| D-012 | FS local par défaut (Paseo fs=false) | 2026-12-10 |
| D-013 | Pas de démon PTY | 2026-12-10 |

## 9. Prochaine décision

Q-005 est tranchée. La prochaine question est **Q-006** : quelles méthodes ACP Paseo utilise réellement (`list`, `fork`, `resume`, `close`, `delete`, `set_config_option`) ?

- Implémenter tout le sous-ensemble `03-acp.md` est sûr.
- Vérifier dans Paseo lesquelles sont exposées par l'UI.
- Ne pas ajouter de méthode sans test Paseo.

La décision Q-005 ne change pas l'ACP : elle change l'implémentation de `shell` et supprime le démon PTY.

# Harsnake — spécifications

> Harnais de codage personnel, **ACP-first**, construit sur le runtime Core d'OpenCode, sans serveur HTTP, sans TUI, sans desktop.
> Nom de travail : **Harsnake** (renommable sans impact sur les specs).
> Statut : **MVP implémenté** dans `src/` (voir [`../README.md`](../README.md)). Les specs restent la cible de référence ; les écarts connus sont listés ci-dessous.

## 1. Objet

Harsnake est un agent de codage lancé par un client ACP (Paseo en priorité). Il :

- parle **ACP sur stdio** (JSON-RPC NDJSON) ;
- exécute une boucle agent sur le **Core d'OpenCode** ;
- persiste ses sessions dans **SQLite** ;
- expose un petit nombre d'outils, optimisés pour les modèles open source cloud et locaux ;
- minimise les tokens envoyés à chaque step ;
- délègue au client ACP ce que le client sait déjà faire (cwd, MCP, permissions, éventuellement FS et terminal).

## 2. Décisions verrouillées

| ID | Décision |
| --- | --- |
| D-001 | ACP est le **seul** protocole public. Pas de HTTP, pas de SSE, pas de WebSocket. |
| D-002 | Le runtime est **Core + ACP**, pas le serveur OpenCode. |
| D-003 | Un process Harsnake = un agent ACP lancé par le client, sur un `cwd`. |
| D-004 | SQLite est la source de vérité des sessions. |
| D-005 | Les providers sont **OpenAI-compatible** en priorité ; les adaptateurs supplémentaires sont opt-in. |
| D-006 | Le budget de tokens est une contrainte de premier ordre, mesurée et testée. |
| D-007 | Les fonctions produit (UI, desktop, push, artefacts cloud, machines, browser) sont hors périmètre. |
| D-008 | Paseo gère les workspaces, worktrees, terminaux et notifications ; Harsnake ne les réimplémente pas. |
| D-009 | Les plugins externes et GUI sont hors MVP. |
| D-010 | Code Mode et les sous-agents sont des extensions, pas des prérequis du MVP. |
| D-011 | Le shell est délégué au terminal ACP quand le client l'annonce (`terminal: true`). |
| D-012 | Le filesystem reste local par défaut (`fs.*: false` dans Paseo 0.18.2). |
| D-013 | Pas de démon PTY : terminal client + fallback local `Bun.spawn`. |

## 3. Carte des spécifications

| Fichier | Contenu |
| --- | --- |
| [`01-produit-et-principes.md`](01-produit-et-principes.md) | vision, utilisateurs, non-buts, principes, métriques |
| [`02-architecture.md`](02-architecture.md) | process, modules, CoreHost, cycle de vie, concurrence, packaging |
| [`03-acp.md`](03-acp.md) | transport ACP, méthodes, mapping, erreurs, Paseo |
| [`04-sessions.md`](04-sessions.md) | modèle durable, inbox, exécution, reprise, fork, états |
| [`05-agent-loop.md`](05-agent-loop.md) | turn, step, streaming, outils, retries, annulation |
| [`06-tools.md`](06-tools.md) | contrat d'outil, registre, permissions, troncature |
| [`07-tools-reference.md`](07-tools-reference.md) | spécification outil par outil |
| [`08-providers-models.md`](08-providers-models.md) | providers, OpenAI-compatible, modèles, capacités, erreurs |
| [`09-context-tokens.md`](09-context-tokens.md) | budget, assemblage, compaction, cache, MCP, mesure |
| [`10-persistence.md`](10-persistence.md) | schéma SQLite, événements, projections, migrations |
| [`11-permissions-securite.md`](11-permissions-securite.md) | permissions ACP, policies, sandbox, secrets, sécurité |
| [`12-mcp.md`](12-mcp.md) | MCP depuis ACP, cycle de vie, outils, lazy disclosure |
| [`13-configuration.md`](13-configuration.md) | config, env, profils, précédence, exemples |
| [`14-prompts.md`](14-prompts.md) | prompts système, outils, compaction, titre, sous-agents |
| [`15-erreurs-observabilite.md`](15-erreurs-observabilite.md) | erreurs, mapping ACP, logs, traces, métriques |
| [`16-tests.md`](16-tests.md) | stratégie de test, fake ACP/provider, golden, budgets |
| [`17-roadmap.md`](17-roadmap.md) | phases, jalons, critères d'acceptation, risques |
| [`18-decisions-ouvertes.md`](18-decisions-ouvertes.md) | questions à trancher, valeurs par défaut proposées |
| [`19-schemas.md`](19-schemas.md) | types canoniques (session, message, outil, provider, ledger) |
| [`20-mapping-core-acp.md`](20-mapping-core-acp.md) | table de correspondance Core ↔ ACP |
| [`21-exploitation.md`](21-exploitation.md) | installation, Paseo, sauvegarde, upgrade, dépannage |
| [`22-skills-commandes-extensions.md`](22-skills-commandes-extensions.md) | skills, commandes, sous-agents, Code Mode, web, plugins |
| [`23-adr-001-paseo-capabilities.md`](23-adr-001-paseo-capabilities.md) | ADR : terminal ACP activé, FS local (Paseo 0.18.2) |

## 4. Conventions

- **DOIT** : obligatoire pour le MVP.
- **DEVRAIT** : recommandé, peut être différé avec justification.
- **PEUT** : optionnel.
- Les identifiants, noms de types, méthodes ACP et chemins restent en anglais.
- Les exigences sont identifiées (`ACP-001`, `SES-012`, `TOK-004`…) pour être testables.
- Les schémas sont donnés en TypeScript/Effect Schema ou en SQL.
- Les tailles sont en tokens **estimés** ; le tokenizer réel est spécifié en `09`.
- Un « step » est un appel modèle ; un « turn » va du prompt à l'inactivité.

## 4.1 État d'implémentation (MVP)

Implémenté et testé :

- ACP stdio (`initialize`, `session/new`, `load`, `list`, `resume`, `prompt`, `cancel`, `close`, `delete`, `fork`, `set_mode`, `set_config_option`) ;
- sessions Core/SQLite, reprise après redémarrage, replay `session/load`, fork `session/fork` (extension ACP Harsnake) ;
- provider OpenAI-compatible (faux provider dans les tests, vrai provider via config) ;
- images en entrée : blocs ACP `image` transmis aux modèles vision, `read` local pour les images ;
- outils Core (read/write/edit/glob/grep…) + permissions ACP, refus converti en tool error sans couper le turn ;
- `shell` via terminal ACP (fallback local) ;
- `webfetch` opt-in via `tools.web.enabled`, avec permission `webfetch` et fetch Core borné ;
- MCP stdio/HTTP via passerelle lazy `mcp.list` / `mcp.describe` / `mcp.call`, `resources` / `read_resource` / `prompts` / `prompt`, allowlist `mcp.allow`, serveurs locaux `mcp.servers`, connexion au premier usage (testé) ;
- sous-agents via l’outil Core `subagent` (testé) ;
- skills explicites et découverte `<cwd>/.harsnake/skills/`, chargées par l’outil `skill` (testé) ;
- Code Mode opt-in via `codemode.enabled` : mode full Core (`path`, `Bun.file`/`Bun.write`/`Bun.Glob`, REPL persistant, `timeout`/`background`) avec catalogue filtré, testé ; `codemode.agents` active en plus `agent()`/`llm()` dans les scripts (testé) ;
- profil `core.profile: "lean"` : watchers désactivés, tools élagués, dépendances directes réduites, et remplacement réel des nœuds optionnels du graphe Location (`Artifact`, `Generate`, `Voice`, `UsageLimits`, `WebSearch`, `Reference`, `Form`, `Rpc`, `WorktreeStrategies`, `McpTool`) via un patch minimal de Core ;
- intégration Paseo 0.18.2 automatisée : daemon réel, provider ACP `harsnake-test`, `initialize`, `session/new`, prompt, permissions et terminal (testé, ignoré si Paseo absent) ;
- ledger de contexte dans `_meta["harsnake/usage"]` (totaux, sections, buckets, budget, compaction) et `token.ledger` ;
- mapping `compaction`, `tool_output`, `tools.shell.mode/maxOutputChars/timeoutMs`, `context.toolOutputMax` ;
- commandes projet `.harsnake/commands/*.md`, `/model`, `/agent`, `/compact`, `available_commands_update` (testé) ;
- modèle annoncé via `configOptions`, changement de modèle via `session/set_config_option` (testé) ;
- reprise après `kill -9`, replay des tool calls, pagination `session/list`, backup/restore (testés) ;
- sécurité : redaction des logs, fichier de log rotatif, permissions DB/config, contrôle `external_directory`, symlinks, blocage `sudo`/commandes destructives (testés) ;
- diagnostics `harsnake doctor` et `harsnake debug config|db|tokens`, CLI `--log-level`/`--model` (testés) ;
- tests : `test/*.test.ts` (44 tests), dont graphe lean, Code Mode full/agents, Paseo, fork, webfetch, image, skills, commandes, modèle, MCP lazy/HTTP/allowlist, crash, backup, sécurité, ledger, logger et CLI.

Optimisation v2 :

- le bundle npm `@opencode/core` contient encore les modules remplacés : le graphe ne les boote plus, mais un build Core tree-shaké reste à faire.

Écarts fonctionnels encore ouverts :

- budget de contexte non imposé par Harsnake : le ledger est observé, mais les plafonds exacts de `09-context-tokens` et la sélection d'historique restent gérés par Core ;
- `additionalDirectories` ACP non appliqués aux accès fichiers ;
- shell background non supporté ;
- MCP resources/prompts/apps/OAuth/SSE non exposés ;
- PDF non testé, Windows non supporté ;
- plugins externes non supportés.

Extensions phase 2 (hors MVP, désactivées par défaut) :

- `websearch` avec provider configuré et permission `network` ;
- génération d'images/vidéos et stockage média (l'entrée image est déjà supportée) ;
- skills UI au-delà de l'outil `skill` ;
- `question` via elicitation, `todowrite`, artifacts, automation, machines, worktrees ;
- tree-shaking physique `core-min`.

## 5. Périmètre de la v1

### Inclus

- ACP stdio : initialize, session/new, load, list, resume, prompt, cancel, close, delete, fork, set_mode, set_config_option.
- Sessions durables, reprise après crash, fork, historique.
- Providers OpenAI-compatible (local et cloud).
- Outils : `read`, `write`, `edit`, `glob`, `grep`, `shell`, `task` (sous-agent), `skill`, `mcp`.
- Permissions ACP.
- Compaction.
- MCP via `session/new`.
- Configuration locale, profils de modèles.
- Token ledger et budgets.
- Tests et observabilité.

### Exclu

- TUI, web, desktop, mobile.
- Serveur HTTP, auth, CORS, SSE, WebSocket.
- GUI plugins, browser, artefacts cloud, push, machines, workspaces, automation.
- Partage de session.
- Multi-utilisateur.
- Multi-tenant.

## 6. Principe directeur

> **Le client est l'interface. Le modèle est la ressource rare. Le disque est la mémoire. Le réseau est optionnel.**

Chaque décision doit répondre à trois questions :

1. Est-ce que cela réduit les tokens envoyés au modèle ?
2. Est-ce que cela reste compréhensible et réparable par une seule personne ?
3. Est-ce que Paseo le fait déjà ?

Si la réponse à la question 3 est « oui », Harsnake ne le fait pas.

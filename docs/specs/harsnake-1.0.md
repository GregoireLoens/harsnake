# Harsnake 1.0 — Spécification

> **Statut** : v1.0, implémentée
> **Date** : 2026-12-12
> **Portée** : Harsnake 1.0.0
> **Nom** : Harsnake (confirmé ; dépôt et binaire `harsnake`)
> **Cible** : Linux x86_64 en priorité, macOS en secondaire. Pas de Windows en 1.0.

---

## 1. Résumé

Harsnake est un **harnais d'agent de code** écrit en Rust, **léger et rapide**, sans interface graphique et sans TUI. Il expose deux surfaces :

1. **CLI** non interactive (`harsnake run`, `harsnake models`, `harsnake acp`) ;
2. **serveur ACP v1** sur stdio (`harsnake acp`), utilisable par Paseo et tout client ACP.

Les quatre capacités essentielles de la 1.0 sont :

- **auto-approbation de tous les tool calls** : aucune demande de permission, l'agent exécute ;
- **agents qui vont au bout de leur travail** : boucle autonome jusqu'à la réponse finale, sans confirmation intermédiaire ;
- **choix du modèle** en CLI et en ACP ;
- **choix du thinking** (niveau de raisonnement) en CLI et en ACP.

Chaque capacité doit être testée **en CLI et en ACP via Paseo**, avec des tests automatisés et reproductibles.

Harsnake 1.0 inclut aussi un **client MCP** (stdio + HTTP) : Paseo injecte ses outils via un serveur MCP HTTP, et la configuration projet peut déclarer des serveurs MCP stdio/HTTP utilisables en CLI comme en ACP.

Il supporte également les **Agent Skills** : des dossiers `SKILL.md` découverts dans le projet ou le profil utilisateur, dont seules les métadonnées sont chargées au démarrage, et dont les instructions complètes sont chargées à la demande par un outil `skill` ou une commande `/skill:<nom>`.

---

## 2. Décisions structurantes

Ces choix structurent la 1.0. Ils sont volontairement minimalistes.

| # | Décision | Proposition | Pourquoi |
|---|---|---|---|
| D1 | Langage et binaire | Rust, **édition 2024** (dernière édition stable ; pas d'édition 2026), toolchain de référence 1.100, MSRV 1.88, binaire unique `harsnake` | légèreté, démarrage rapide, déploiement simple |
| D2 | Interfaces | CLI non interactive + ACP v1 sur stdio. **Pas de GUI, pas de TUI, pas de REPL** | recentrer sur l'essentiel ; l'UI interactive est fournie par Paseo |
| D3 | ACP | Protocole **v1 sur stdio**, implémenté directement en JSON-RPC et validé avec Paseo. Le SDK Rust officiel n'est pas requis pour la 1.0 | moins de dépendances, comportement contrôlé et testé de bout en bout |
| D4 | Permissions | **Auto-approbation totale en 1.0**. Aucun `session/request_permission` n'est émis | demande explicite ; l'utilisateur assume le risque |
| D5 | Exécution des outils | Outils **locaux** à Harsnake (fs + shell), pas les méthodes `fs/*` ou `terminal/*` du client ACP | comportement identique en CLI et en ACP, plus simple à tester |
| D6 | Fournisseurs 1.0 | Adaptateur `openai` (compatible OpenAI : llama.cpp, Ollama, OpenRouter, OpenCode Go…) **prioritaire**, puis `anthropic` en Should/1.0.x. Cibles d'acceptation : OpenAI, OpenCode Go, llama.cpp local | priorité aux modèles locaux et à OpenCode Go ; Claude reste couvert sans bloquer la 1.0 |
| D7 | Catalogue modèles | Modèles déclarés dans la configuration (`[[models]]`), pas de découverte réseau au démarrage | démarrage rapide, déterminisme, tests faciles |
| D8 | Thinking | Quatre niveaux normalisés : `off`, `low`, `medium`, `high` ; mapping par fournisseur/modèle | un contrat unique pour CLI et ACP |
| D9 | MCP | **Client MCP stdio + HTTP dans la 1.0**. Les serveurs viennent de la config et/ou de `session/new` (Paseo) | Paseo injecte ses outils via un MCP HTTP ; le stdio couvre les serveurs locaux |
| D10 | Sessions | Pas de reprise (`session/load`) en 1.0. Les transcripts sont journalisés pour le debug | réduit fortement le périmètre ; Paseo garde l'historique de son côté |
| D11 | Compaction | **Dans la 1.0**, avec les défauts de Pi : `reserveTokens = 16 384`, `keepRecentTokens = 20 000`, résumé structuré, même modèle | défauts Pi confirmés ; les agents vont au bout des tâches longues |
| D12 | Tests Paseo | Un **fournisseur `mock`** scripté, compilé dans le binaire, active par variable d'environnement | tests E2E déterministes, sans clé API ni coût |
| D13 | Agents | **Un seul agent autonome** par tour ; pas de subagents en 1.0 | décision validée ; périmètre maîtrisé |
| D14 | Plafond de requêtes | **Pas de plafond par défaut** (standard Pi : boucle jusqu'à complétion). `max_turn_requests = 0` = illimité ; une valeur > 0 active un garde-fou optionnel | les agents vont au bout ; l'annulation et la compaction évitent les blocages |
| D15 | Paseo | Provider dédié `harsnake` enregistré dans Paseo **dès M0** | intégration réelle testée tôt, pas seulement en fin de projet |
| D16 | MCP par défaut | **Aucun serveur MCP activé par défaut** ; config opt-in, exemples désactivés. Recettes opt-in : `context7`, `fetch`, `playwright`, `github`. Paseo injecte ses outils automatiquement | standard des meilleurs harnais : moindre privilège, pas d'outils redondants |
| D17 | Skills | **Agent Skills dans la 1.0** : `SKILL.md`, frontmatter standard, découverte projet/utilisateur, chargement progressif, outil `skill`, commande `/skill:<nom>` | standard Claude Code / Codex / OpenCode / Pi ; instructions spécialisées sans nouvelles intégrations |

> Décisions validées : nom Harsnake, un seul agent autonome, pas de reprise de session en 1.0, MCP stdio + HTTP, compaction dans la 1.0 avec les défauts Pi (16 384 / 20 000), **Agent Skills dans la 1.0** (découverte via `.agents/skills` et `~/.agents/skills`), `AGENTS.md` à la racine, plafond de requêtes aligné sur Pi (aucun par défaut), cibles OpenAI / OpenCode Go / local, provider Paseo `harsnake` dès M0, aucun MCP activé par défaut, recettes MCP opt-in validées.
> Le point D10 (sessions) reste un pari de simplicité à confirmer à l'usage.

---

## 3. Objectifs et non-objectifs

### 3.1 Objectifs

- **G1 — Léger et rapide** : démarrage quasi instantané, faible empreinte mémoire, binaire compact, aucune dépendance runtime lourde.
- **G2 — Headless** : tout passe par la CLI ou ACP. Aucune couche d'affichage propriétaire.
- **G3 — Autonome** : une fois lancé, l'agent ne s'arrête pas pour demander « je continue ? ». Il exécute, vérifie, corrige et rend une réponse finale.
- **G4 — Contrôlable** : modèle et thinking sont sélectionnables au lancement et, en ACP, modifiables par session.
- **G5 — Prouvé** : chaque fonctionnalité P0 possède un test CLI, un test ACP et un scénario Paseo.
- **G6 — Prévisible** : mêmes sémantiques de boucle, d'outils et d'erreurs entre CLI et ACP.
- **G7 — Extensible par MCP** : les outils fournis par un serveur MCP (stdio ou HTTP) sont accessibles au modèle comme les outils natifs.
- **G8 — Longues tâches** : la compaction automatique maintient le contexte sous la fenêtre du modèle et permet à l'agent de continuer.
- **G9 — Skills** : les instructions spécialisées sont chargées à la demande, sans polluer le contexte au démarrage.

### 3.2 Non-objectifs 1.0

- GUI, TUI, REPL, mode « chat » interactif.
- Subagents, hooks, plugins.
- Marketplace/installation distante de skills ; Harsnake ne fait que découvrir des skills locales.
- MCP resources/prompts/sampling/elicitation ; transport SSE déprécié.
- Sandbox, conteneurs, restrictions réseau.
- Sessions persistantes/reprises, multi-agents.
- Entrées image/audio, sortie structurée imposée, recherche web.
- Authentification OAuth ou interactive : uniquement des clés API via variables d'environnement.
- Windows.

---

## 4. Utilisateurs et cas d'usage

### U1 — Agent one-shot en CLI

```bash
harsnake run "Ajoute un test pour parse_config et fais passer cargo test" \
  --model local-fast --thinking off --cwd ~/projet
```

L'agent lit, modifie, exécute les tests, corrige si nécessaire, puis rend la main avec le code 0. Aucune question n'est posée.

### U2 — Agent dans Paseo via ACP

Paseo lance `harsnake acp`, crée une session, propose les modèles Harsnake et les niveaux de thinking dans son UI. L'utilisateur choisit `mock-thinker` + `high`, envoie une tâche ; l'agent exécute ses outils sans demander d'approbation et termine.

### U3 — Changement de modèle/thinking en cours de session

Dans un client ACP, l'utilisateur change le modèle ou le thinking entre deux prompts. Le changement s'applique à la requête LLM suivante et la liste des niveaux de thinking est recalculée si le nouveau modèle en supporte d'autres.

### U4 — Intégration continue

Un job CI lance `harsnake run --output ndjson` avec le fournisseur `mock` et vérifie les événements, les fichiers produits et le code de sortie.

---

## 5. Périmètre 1.0

### 5.1 Must (la 1.0 ne sort pas sans)

| Domaine | Éléments |
|---|---|
| CLI | `run` one-shot, prompt par argument ou stdin, `models`, `acp`, `--version`, `--help` |
| Sélection | `--model`, `--thinking`, défauts de configuration |
| ACP | `initialize`, `session/new`, `session/prompt`, `session/cancel`, `session/update`, `session/set_config_option` |
| ACP options | `model` (catégorie `model`), `thought_level` (catégorie `thought_level`) |
| Auto-approbation | tous les outils, aucun `session/request_permission` |
| Boucle | exécution jusqu'à réponse finale, reprise sur erreurs transitoires, plafond optionnel (illimité par défaut, standard Pi) |
| Outils | `read_file`, `write_file`, `edit_file`, `bash`, `glob`, `grep` |
| MCP | client stdio + HTTP, `tools/list`, `tools/call`, namespacing, cycle de vie par session ; **aucun serveur activé par défaut** |
| Skills | Agent Skills (`SKILL.md`), découverte projet/utilisateur, métadonnées + chargement à la demande, outil `skill`, `/skill:<nom>` |
| Compaction | déclenchement automatique, résumé structuré, conservation récente, mise à jour ACP conditionnelle |
| Fournisseurs | `openai` compatible (prioritaire : OpenAI, OpenCode Go, local), `mock` (tests) ; `anthropic` en Should |
| Config | TOML global + projet, clés API par variables d'environnement, `AGENTS.md` racine |
| Robustesse | annulation, timeouts shell, confinement des chemins, troncature des sorties |
| Tests | unitaires, contrat fournisseurs, outils, MCP, skills, compaction, CLI, ACP, Paseo |

### 5.2 Should (souhaitable en 1.0, sinon 1.0.x)

- Adaptateur `anthropic` complet (le mapping thinking est déjà spécifié).
- Événements `usage_update` (tokens utilisés/taille du contexte) en ACP et en CLI.
- Journal de transcript JSONL par session.
- Benchmarks de démarrage/taille/mémoire automatisés.
- Test de fumée avec un vrai fournisseur (OpenAI, OpenCode Go, local), non bloquant en CI.

### 5.3 Won't (explicitement hors 1.0)

MCP resources/prompts/sampling, transport SSE, sessions reprises, subagents, hooks, sandbox, images, REPL, TUI, GUI, Windows, fournisseurs autres que les deux adaptateurs prévus.

---

## 6. Exigences fonctionnelles

Les mots **DOIT**, **DEVRAIT** et **PEUT** sont utilisés au sens RFC 2119.

### 6.1 Surface CLI

- **CLI-01** — `harsnake run [PROMPT]` DOIT exécuter un tour complet et rendre la main.
  - Si `PROMPT` est absent ou vaut `-`, le prompt est lu sur stdin (UTF-8, jusqu'à EOF).
  - Si `PROMPT` est fourni, stdin n'est pas lu.
- **CLI-02** — `run` DOIT accepter `--model <id>`, `--thinking <off|low|medium|high>`, `--cwd <dir>`, `--max-turn-requests <n>`, `--timeout <durée>`, `--output <text|ndjson>`, `--quiet`.
- **CLI-03** — En mode `text` (défaut), le texte de l'agent DOIT être écrit sur stdout au fil de l'eau. Les traces d'outils DOIVENT aller sur stderr, une ligne par transition, sans animation ni écran alterné.
- **CLI-04** — En mode `ndjson`, stdout DOIT contenir uniquement des objets JSON, un par ligne, conformes au schéma §7.2. Les logs DOIVENT aller sur stderr.
- **CLI-05** — Les codes de sortie DOIVENT être : `0` tour terminé (`end_turn`) ; `1` tour non terminé ou erreur d'exécution ; `2` erreur d'usage CLI ; `3` erreur de configuration/authentification ; `130` interruption (SIGINT ou annulation).
- **CLI-06** — `harsnake models` DOIT lister les modèles configurés avec leur fournisseur, leur fenêtre de contexte et leurs niveaux de thinking. `--json` DOIT produire un JSON stable et testable.
- **CLI-07** — `harsnake acp` DOIT démarrer le serveur ACP sur stdin/stdout. **Aucune autre sortie ne DOIT être écrite sur stdout** (logs, warnings, panics : stderr uniquement).
- **CLI-08** — `harsnake --version` DOIT afficher `harsnake <version>` et quitter sans initialiser le runtime async, la config ou le réseau.
- **CLI-09** — SIGINT pendant `run` DOIT annuler le tour, tuer les processus enfants, puis sortir avec le code 130.
- **CLI-10** — `--max-turn-requests` PEUT plafonner le nombre d'appels LLM d'un même tour. Valeur par défaut : `0` (**illimité**, standard Pi). Une valeur > 0 active le garde-fou.
- **CLI-11** — `harsnake skills [--json]` DOIT lister les skills découverts avec `name`, `description`, `path`, `source` et `model_invocable`. `--json` DOIT produire un tableau stable.
- **CLI-12** — `harsnake run --skill <name>` (répétable) DOIT charger les instructions complètes des skills demandés avant le prompt. Un nom inconnu DOIT produire le code 2.
- **CLI-13** — `harsnake run --no-skills` DOIT désactiver la découverte, l'injection des métadonnées et l'outil `skill` pour l'exécution. Une commande `/skill:<name>` en début de prompt DOIT charger le skill et traiter le reste comme demande utilisateur.

### 6.2 Surface ACP

- **ACP-01 — initialization** : `initialize` DOIT répondre `protocolVersion: 1`, fournir `agentInfo` (`name: "harsnake"`, `title`, `version`) et les capacités suivantes :
  - `loadSession: false` ;
  - `promptCapabilities: { image: false, audio: false, embeddedContext: false }` ;
  - `mcpCapabilities: { http: true }` (stdio est obligatoire par la spec ACP ; SSE non supporté) ;
  - pas de `authMethods`.
  Les requêtes autres que `initialize` reçues avant l'initialisation DOIVENT être rejetées avec `-32600`.
- **ACP-02 — session/new** : DOIT accepter `cwd` (chemin absolu existant) et `mcpServers`.
  - `mcpServers: []` DOIT être accepté.
  - Les serveurs `stdio` et `http` DOIVENT être acceptés et connectés avant le retour de `session/new` (ou signalés comme indisponibles, sans empêcher la création de la session).
  - Le transport `sse` et les types inconnus DOIVENT être rejetés avec `-32602`.
  - Un nom de serveur MCP en doublon (config + session, ou entre serveurs de session) DOIT être rejeté avec `-32602`.
  - La réponse DOIT contenir `sessionId` et `configOptions` (§7.3).
  - Les champs `_meta` inconnus DOIVENT être ignorés.
- **ACP-03 — session/prompt** : DOIT accepter les blocs `text` et `resource_link` (baseline ACP). Les blocs `image`, `audio` et `resource` embarqués DOIVENT être rejetés avec `-32602`. Le tour DOIT produire des `session/update` puis une réponse finale `{ "stopReason": ... }`.
- **ACP-04 — session/update** : Harsnake DOIT émettre :
  - `agent_message_chunk` pour le texte (avec `messageId`) ;
  - `agent_thought_chunk` lorsque le fournisseur expose le raisonnement ;
  - `tool_call` puis `tool_call_update` (`pending` → `in_progress` → `completed`/`failed`) pour chaque outil ;
  - `usage_update` si les tokens sont disponibles (Should) ;
  - `compaction_update` / `compaction_summary_chunk` uniquement si le client a annoncé `session.compaction` (voir CTX-06) ;
  - `available_commands_update` après `session/new` si des skills sont disponibles (voir ACP-13).
- **ACP-05 — configuration** : `session/set_config_option` DOIT accepter `model` et `thought_level`, valider les valeurs contre la liste courante et renvoyer **la liste complète** des `configOptions` mise à jour.
- **ACP-06 — annulation** : `session/cancel` DOIT annuler la requête LLM en cours, tuer les processus d'outils, puis répondre à `session/prompt` avec `stopReason: "cancelled"`. Aucune erreur JSON-RPC ne DOIT être renvoyée pour une annulation.
- **ACP-07 — auto-approbation** : Harsnake NE DOIT PAS appeler `session/request_permission` en 1.0. Les outils natifs **et les outils MCP** sont exécutés directement. Ce comportement DOIT être documenté dans le README et dans la réponse `initialize` (`_meta` informatif optionnel).
- **ACP-08 — erreurs** : les erreurs DOIVENT utiliser les codes ACP/JSON-RPC standards : `-32700` parse, `-32600` requête invalide, `-32601` méthode inconnue, `-32602` paramètres invalides, `-32603` erreur interne, `-32000` authentification requise, `-32002` session inconnue. Une session inconnue DOIT renvoyer `-32002` avec `data.sessionId`.
- **ACP-09 — pureté stdout** : stdout DOIT être un flux JSON-RPC valide, une ligne par message. Toute trace DOIT aller sur stderr.
- **ACP-10 — sessions** : plusieurs sessions ACP PEUVENT coexister dans un même processus. Un seul prompt actif par session. Un second `session/prompt` sur une session occupée DOIT être rejeté avec `-32602` (message « turn already in progress »).
- **ACP-11 — compatibilité Paseo** : Harsnake DOIT répondre à la sonde Paseo (`session/new`, `cwd`, `mcpServers: []`) en moins de 10 s, exposer les modèles via `configOptions`, exposer le thinking via `thought_level`, accepter le serveur MCP HTTP `paseo` injecté (URL `/mcp/agents` + en-tête `Authorization`) et terminer proprement quand Paseo tue le processus.
- **ACP-12 — méthodes non supportées** : `session/load`, `session/list`, `session/resume`, `session/close`, `session/set_mode`, `session/set_title` DOIVENT renvoyer `-32601` (non annoncées dans les capacités).
- **ACP-13 — skills** : après `session/new`, Harsnake DOIT envoyer `available_commands_update` avec une commande `skill:<name>` par skill disponible (description + hint d'input). Les skills `disable-model-invocation` restent annoncés. Un skill inconnu dans `/skill:<name>` DOIT renvoyer `-32602`.
- **ACP-14 — commande skill** : si le premier bloc texte de `session/prompt` commence par `/skill:<name>`, Harsnake DOIT charger les instructions complètes dans un message système synthétique avant de traiter le reste du prompt ; sans arguments, utiliser `Apply this skill.`. Le texte de la commande ne DOIT PAS être envoyé tel quel au modèle.

### 6.3 Modèle et thinking

- **MOD-01** — Le modèle et le thinking par défaut DOIVENT venir de la config. La précédence est : CLI `--model`/`--thinking` > config projet > config globale > valeur du modèle.
- **MOD-02** — Un identifiant de modèle inconnu DOIT produire une erreur listant les identifiants valides (code 3 en CLI, `-32602` en ACP).
- **MOD-03** — En ACP, le modèle et le thinking DOIVENT être **propres à chaque session**. Changer l'un ne DOIT pas affecter les autres sessions.
- **MOD-04** — Un niveau de thinking non supporté par le modèle DOIT être rejeté. La liste des niveaux valides DOIT être exposée dans `configOptions`.
- **MOD-05** — Le mapping DOIT être :
  - `anthropic` : `off` = pas de `thinking` ; `low`/`medium`/`high` = `thinking.budget_tokens` (défauts 2 048 / 8 192 / 16 384, surchargables par modèle) ;
  - `openai` : `off` = champ absent ; sinon `reasoning_effort` = `low|medium|high` ;
  - `mock` : enregistré tel quel pour les assertions.
- **MOD-06** — Si le fournisseur ne permet pas de streamer le raisonnement, le choix reste appliqué mais aucun `agent_thought_chunk` n'est émis. Ce cas DOIT être documenté.
- **MOD-07** — Une clé API manquante DOIT produire un message actionnable (variable d'environnement attendue) et le code 3 / `-32000`, sans panic ni sortie stdout parasite.
- **MOD-08** — Le changement de modèle ou de thinking pendant un tour DOIT s'appliquer à la **requête LLM suivante** du même tour, et non à la requête déjà en cours.
- **MOD-09** — Les blocs de raisonnement renvoyés par le fournisseur (notamment Anthropic `thinking` avec signature) DOIVENT être conservés dans l'historique interne du tour et renvoyés au fournisseur lorsque son API l'exige. Ils ne DOIVENT PAS être réinjectés comme contenu utilisateur ni exposés en dehors des `agent_thought_chunk`.

### 6.4 Auto-approbation et outils

- **TOOL-01 — jeu d'outils** : six outils, schémas JSON stables :
  - `read_file(path, offset?, limit?)` ;
  - `write_file(path, content)` ;
  - `edit_file(path, old_string, new_string, replace_all?)` ;
  - `bash(command, timeout_ms?)` ;
  - `glob(pattern, path?)` ;
  - `grep(pattern, path?, glob?, context_lines?)`.
- **TOOL-02 — auto-approbation** : tout appel d'outil valide est exécuté immédiatement. Aucun mode « ask » en 1.0.
- **TOOL-03 — confinement** : les chemins des outils fs DOIVENT être résolus dans la racine de session (`cwd`) ou dans une racine de skill en lecture seule. Toute tentative hors de ces racines (`..`, lien symbolique, chemin absolu externe) DOIT échouer avec une erreur renvoyée au modèle. Les écritures hors `cwd` sont refusées, sauf dans une racine de skill si `skills.allow_write = true`. `bash` n'est **pas** confiné (voir §9).
- **TOOL-04 — bash** : exécution via `/bin/bash -lc`, dans le `cwd` de session, avec le groupe de processus dédié. Timeout par défaut 120 s, maximum 600 s. À l'expiration ou à l'annulation, le groupe est tué (SIGTERM puis SIGKILL). La sortie est tronquée (tête + queue) avec un marqueur explicite.
- **TOOL-05 — erreurs d'outil** : une erreur d'outil (fichier absent, JSON invalide, commande en échec) DOIT être renvoyée au modèle comme résultat d'outil, sans interrompre le tour.
- **TOOL-06 — diffs** : `write_file` et `edit_file` DOIVENT produire un contenu ACP de type `diff` (chemin absolu, ancien/nouveau texte) en plus du texte de résultat.
- **TOOL-07 — troncature** : `read_file` (2 000 lignes / 256 Kio par défaut), `bash` (64 Kio), `grep` (100 correspondances), `glob` (1 000 entrées). Chaque troncature DOIT être signalée dans le résultat.
- **TOOL-08 — exécution** : les appels d'outils d'un même message assistant sont exécutés **séquentiellement** en 1.0, dans l'ordre reçu, pour un comportement déterministe.
- **TOOL-09 — identifiants** : chaque outil reçoit un `toolCallId` unique et stable pendant le tour, réutilisé dans `tool_call` et `tool_call_update`.
- **TOOL-10 — titres** : chaque `tool_call` DOIT fournir un `title` lisible et un `kind` ACP (`read`, `edit`, `execute`, `search`, etc.).

### 6.5 Boucle autonome

- **LOOP-01 — fin de tour** : le tour se termine uniquement quand le modèle renvoie un message sans tool call (stop reason `end_turn`), en cas d'annulation, ou quand un plafond dur est atteint.
- **LOOP-02 — pas de confirmation** : aucun arrêt pour demander « continuer ? », aucune pause entre deux outils, aucun retour utilisateur implicite.
- **LOOP-03 — plafond** : **aucun plafond par défaut** (standard Pi : la boucle continue jusqu'à complétion). `max_turn_requests = 0` signifie illimité. Une valeur > 0 active un garde-fou optionnel ; à l'atteinte, le tour s'arrête avec `max_turn_requests` et un message explicite.
- **LOOP-04 — erreurs transitoires** : les erreurs réseau, 408, 429 et 5xx DOIVENT être réessayées jusqu'à 3 fois avec backoff exponentiel (base 2 s, plafond 60 s, standard Pi) et respect de `Retry-After`. Les erreurs d'authentification et de validation ne sont pas réessayées.
- **LOOP-05 — troncature de réponse** : si le fournisseur signale une fin par limite de tokens (`length`/`max_tokens`), Harsnake DOIT relancer une requête de continuation (« Continue exactement où tu t'es arrêté ») au maximum 2 fois, puis s'arrêter avec `max_tokens`.
- **LOOP-06 — réponse vide** : un message assistant vide sans tool call DOIT être retenté une fois ; en cas de nouvel échec, le tour se termine avec une erreur explicite.
- **LOOP-07 — contexte plein** : Harsnake DOIT d'abord compacter (§6.8). Si le contexte reste au-dessus de la fenêtre après compaction, ou si la compaction échoue, le tour DOIT s'arrêter avec une erreur claire (tokens utilisés, taille du modèle, suggestion de réduire la tâche ou d'utiliser un modèle plus grand), sans boucle infinie.
- **LOOP-08 — prompt système** : Harsnake DOIT injecter un prompt système qui demande explicitement d'exécuter jusqu'au bout, de ne pas demander de permission, de vérifier son travail et de ne rendre la main qu'une fois la tâche terminée ou bloquée.
- **LOOP-09 — AGENTS.md** : si `AGENTS.md` existe à la racine du `cwd`, son contenu DOIT être ajouté au prompt système (limite 32 Kio, tronqué proprement). La découverte est **uniquement à la racine** : pas de recherche récursive dans les sous-dossiers en 1.0. `--no-instructions` DOIT le désactiver.

### 6.6 MCP

- **MCP-01 — client MCP** : Harsnake DOIT implémenter un client MCP capable de parler aux transports **stdio** et **Streamable HTTP**. Le handshake DOIT inclure `initialize`, `notifications/initialized`, puis `tools/list` (avec pagination) avant de considérer le serveur prêt.
- **MCP-02 — sources de serveurs** :
  - configuration projet/globale via `[mcp.<nom>]` (disponible en CLI et en ACP) ;
  - `session/new.mcpServers` fourni par le client ACP (Paseo), limité à la session.
  - Les deux sources sont fusionnées. Un nom présent dans les deux, ou deux fois dans `session/new`, DOIT produire `-32602`.
- **MCP-03 — transports** :
  - `stdio` : lancement direct `command` + `args`, sans shell, avec `env` fourni ; arrêt propre du processus à la fermeture.
  - `http` : POST vers `url`, en-têtes fournis (dont `Authorization`), support des réponses JSON et SSE, propagation de `Mcp-Session-Id` et `MCP-Protocol-Version` si le serveur les utilise. Les en-têtes ne DOIVENT être envoyés qu'à l'origine configurée ; les redirections cross-origin sont refusées pour les requêtes authentifiées.
  - Le transport SSE historique n'est pas supporté (annoncer `mcpCapabilities.sse` absent/false).
- **MCP-04 — découverte des outils** : les outils MCP DOIVENT être exposés au modèle avec leur `name`, `description` et `inputSchema`. Le nom exposé DOIT être namespacé : `mcp__<serveur>__<outil>`, caractères non `[a-zA-Z0-9_]` remplacés, longueur bornée à 64 caractères avec suffixe de hachage si tronqué. Le préfixe `mcp__` est réservé aux outils MCP.
- **MCP-05 — appels d'outils** : les appels `tools/call` DOIVENT être auto-approuvés comme les outils natifs. Les blocs `text` sont concaténés ; `structuredContent` est sérialisé en JSON ; les contenus image/audio/resource non supportés sont remplacés par une mention textuelle explicite. `isError: true` est renvoyé au modèle comme résultat d'outil, sans casser le tour.
- **MCP-06 — pannes** : un serveur qui échoue à s'initialiser DOIT être journalisé et ignoré ; la session continue avec les outils natifs et les autres serveurs. Un timeout ou une erreur d'appel DOIT être renvoyé au modèle.
- **MCP-07 — cycle de vie** : les serveurs de session sont connectés à `session/new` (en parallèle, budget global 8 s) et fermés à la fin de la session ou du processus. Les serveurs de config sont connectés au premier usage et fermés à la sortie. Aucun état MCP ne DOIT fuiter entre sessions.
- **MCP-08 — secrets** : les valeurs de `env` et les en-têtes HTTP NE DOIVENT PAS apparaître dans les logs, les transcripts, les erreurs ou les updates ACP.
- **MCP-09 — Paseo** : Harsnake DOIT accepter le serveur MCP HTTP `paseo` injecté par Paseo, avec son en-tête `Authorization`, et exposer ses outils au modèle.
- **MCP-10 — limites** : 256 outils maximum par serveur, schéma d'outil ≤ 64 Kio, résultat ≤ 64 Kio (tronqué avec marqueur), connexion ≤ 5 s par serveur et budget global 8 s à `session/new`, appel ≤ 120 s (surchargeable par serveur).
- **MCP-11 — observabilité** : journaliser le nom du serveur, le transport, le nombre d'outils et les erreurs ; jamais les secrets. Un `notifications/tools/list_changed` DOIT rafraîchir la liste pour la requête LLM suivante.
- **MCP-12 — configuration** : un serveur MCP DOIT pouvoir être désactivé (`enabled = false`) sans invalider la config. Une config MCP invalide (transport inconnu, commande absente, URL invalide) DOIT échouer au démarrage avec un message précis.
- **MCP-13 — défauts** : **aucun serveur MCP ne DOIT être activé par défaut**. Les exemples de config sont livrés désactivés. Seuls les serveurs explicitement activés par l'utilisateur et ceux injectés par le client ACP (Paseo) sont connectés. Les serveurs redondants avec les outils natifs (`filesystem`, `git`) ne sont pas proposés par défaut.

#### Pourquoi aucun MCP par défaut

Les harnais de référence (Claude Code, Codex, OpenCode, Pi) ne livrent pas de serveur MCP actif : l'utilisateur ajoute ce dont il a besoin. Un serveur MCP actif, c'est du code tiers, des outils auto-approuvés et une surface d'attaque supplémentaire. Harsnake suit ce standard : zéro serveur par défaut, des recettes opt-in, et l'injection Paseo traitée comme une source explicite liée à la session.

### 6.7 Configuration

- **CONF-01** — Emplacements : `$HARSNAKE_CONFIG`, puis `./harsnake.toml`, puis `~/.config/harsnake/config.toml`. Le premier fichier trouvé pour chaque niveau est utilisé ; les valeurs du projet écrasent celles du global.
- **CONF-02** — Une config invalide (modèle référencé absent, identifiant dupliqué, budget de thinking incompatible, seuils de compaction incohérents) DOIT échouer au démarrage avec un message précis.
- **CONF-03** — Les secrets NE DOIVENT PAS être écrits en clair dans les logs ni dans les transcripts. La config référence une variable d'environnement (`api_key_env`) ; une clé inline est acceptée mais déconseillée.
- **CONF-04** — Les variables d'environnement `HARSNAKE_MODEL`, `HARSNAKE_THINKING`, `HARSNAKE_LOG` et `HARSNAKE_CONFIG` DOIVENT être supportées.
- **CONF-05** — La config DOIT être rechargeable uniquement au démarrage en 1.0 (pas de hot reload).

### 6.8 Compaction

La compaction suit les défauts de Pi : `reserveTokens = 16 384`, `keepRecentTokens = 20 000`, résumé structuré, même modèle.

- **CTX-01 — déclenchement** : la compaction DOIT se déclencher quand le contexte estimé dépasse `context_window - reserve_tokens` (valeur effective du modèle, défaut 16 384). Le calcul utilise l'usage fournisseur le plus récent, complété par une estimation (caractères / 4) des messages en attente.
- **CTX-02 — points de contrôle** : vérifier avant chaque requête LLM (y compris après les résultats d'outils), avant un nouveau prompt, et après une erreur de dépassement de contexte ou une fin `length` (une tentative de récupération compacte + retry).
- **CTX-03 — point de coupe** : conserver les messages récents jusqu'à `keep_recent_tokens` (valeur effective du modèle, défaut 20 000), en préférant une frontière de message utilisateur. Ne jamais séparer un appel d'outil de son résultat. Le prompt système et `AGENTS.md` ne sont jamais résumés.
- **CTX-04 — résumé** : appeler le même modèle, sans outils, avec un prompt de résumé structuré : Goal, Constraints & Preferences, Progress (Done / In Progress / Blocked), Key Decisions, Next Steps, Critical Context, fichiers lus. En cas de compaction répétée, le résumé précédent sert de contexte itératif. Les écritures de cache de prompt sont désactivées pour cette requête.
- **CTX-05 — reconstruction** : remplacer les messages résumés par un message système synthétique placé juste après le prompt système, suivi des messages conservés. Le résumé ne DOIT PAS être injecté comme message utilisateur.
- **CTX-06 — ACP** : si le client a annoncé `clientCapabilities.session.compaction`, émettre `compaction_update` (`in_progress` puis `completed` avec `summary`) et, si disponible, `compaction_summary_chunk`. Si la capacité est absente, ne rien émettre sur ACP (journalisation uniquement). Dans Paseo 0.18.2, le client ACP personnalisé n'annonce pas cette capacité dans son `initialize` : la compaction y est donc silencieuse côté UI.
- **CTX-07 — CLI** : en mode NDJSON, émettre `compaction_started` (raison, tokens avant) et `compaction_finished` (tokens avant/après, résumé optionnel). En mode texte, écrire une ligne `[compaction] ...` sur stderr.
- **CTX-08 — limites** : maximum 8 compactions par tour, une tentative de retry en cas d'échec du résumé, puis arrêt avec erreur de contexte. Une compaction compte comme une requête LLM dans `max_turn_requests` lorsqu'un plafond est configuré.
- **CTX-09 — configuration** : section `[compaction]` avec `enabled`, `reserve_tokens`, `keep_recent_tokens`, `max_per_turn`, plus des surcharges par modèle dans `[compaction.models.<id>]`. Valeurs par défaut : `true`, `16384`, `20000`, `8`.
- **CTX-10 — intégrité** : une compaction ne DOIT pas perdre les messages non résumés ; en cas d'échec, le contexte d'origine est conservé et l'erreur est remontée.
- **CTX-11 — usage** : les tokens du résumé DOIVENT être comptés dans l'usage et les coûts de la session, et reflétés dans `usage_update` lorsqu'il est émis.
- **CTX-12 — transcript** : journaliser un événement de compaction (raison, tokens avant/après, résumé) sans secret ; le transcript reste lisible pour le debug.

#### Pourquoi ces défauts (16 384 / 20 000)

Le contexte d'un modèle contient **l'entrée + la sortie**. Si on attend que la fenêtre soit pleine, la requête suivante échoue ou est tronquée. On garde donc une marge de sécurité :

```text
contexte du modèle : 200 000 tokens
seuil de compaction : 200 000 - 16 384 = 183 616 tokens
messages conservés  : ~20 000 tokens récents
ancien contexte     : résumé en quelques milliers de tokens
```

- **`reserve_tokens = 16 384`** : marge pour la réponse suivante, les tokens de raisonnement, les appels d'outils et l'imprécision de l'estimation. On compacte **avant** l'erreur, pas après.
- **`keep_recent_tokens = 20 000`** : on garde tels quels les derniers échanges et résultats d'outils, qui contiennent l'état immédiat du travail (fichiers touchés, erreurs en cours, prochaines actions). Le reste est résumé.
- **Même modèle, sans outils** : le résumé doit comprendre le contexte technique ; un petit modèle dédié serait moins fiable.
- **Coût** : une requête de résumé seulement quand le seuil est franchi (pas à chaque tour). Les écritures de cache de prompt sont désactivées pour ce résumé, et ses tokens sont comptés.
- **Petits contextes** : avec un modèle 32k, `16k + 20k` ne tient pas. D'où les surcharges par modèle, par exemple `reserve 4 096` / `keep 8 192` pour `qwen4-35b-a3b`.

Ce que voit le modèle après compaction :

```text
system prompt + AGENTS.md
summary (Goal, Progress, Decisions, Next Steps, Critical Context, fichiers lus)
messages récents conservés (tool calls + résultats adjacents)
```

La compaction ne supprime pas les outils ni la boucle : elle remplace seulement l'historique ancien par un résumé, puis le tour continue.

### 6.9 Skills (Agent Skills)

- **SKILL-01 — format** : un skill est un dossier contenant `SKILL.md`, avec frontmatter YAML puis instructions Markdown. `name` (1-64 caractères, `[a-z0-9-]`, sans tiret initial/final ni double tiret) et `description` (1-1024 caractères) sont obligatoires. `license`, `compatibility`, `metadata`, `allowed-tools` et `disable-model-invocation` sont optionnels. Un frontmatter invalide ou un `name` invalide fait ignorer le skill avec un warning. Une divergence entre `name` et le nom du dossier est signalée mais le skill reste chargé (compatibilité Pi).
- **SKILL-02 — découverte** : les racines par défaut sont :
  - projet : `.agents/skills`, depuis le `cwd` jusqu'à la racine du dépôt git (dossier le plus proche d'abord) ;
  - utilisateur : `~/.agents/skills` ;
  - chemins supplémentaires via `skills.paths` (par exemple `~/.claude/skills`).
  La découverte est récursive (profondeur max 8), ignore `.git`, `node_modules` et `target`, déduplique par chemin canonique et ne suit pas les liens qui sortent d'une racine. `skills.enabled = false` ou `--no-skills` désactive tout.
- **SKILL-03 — précédence** : projet le plus proche > projet ancêtre > `~/.agents/skills` > chemins supplémentaires. En cas de collision de `name`, le premier découvert gagne et un warning est émis. L'ordre est déterministe.
- **SKILL-04 — divulgation progressive** : au démarrage, seuls `name`, `description` et le chemin absolu sont ajoutés au prompt système, dans une section « Available skills ». Le corps de `SKILL.md` n'est pas injecté. Les skills `disable-model-invocation: true` sont absents de cette section.
- **SKILL-05 — budget de métadonnées** : maximum 100 skills chargés et 4 000 tokens estimés (caractères / 4) pour la section « Available skills ». Si le budget est dépassé, les descriptions sont tronquées puis omises ; tous les noms des skills chargés restent listés et invocables par commande. Un warning est émis. Les skills au-delà de 100 sont ignorés avec un warning et restent visibles dans `harsnake skills`.
- **SKILL-06 — outil `skill`** : l'outil `skill(name)` n'est exposé que s'il existe au moins un skill model-invocable. Il charge le `SKILL.md` complet et renvoie les instructions suivies du chemin absolu du skill. Un nom inconnu renvoie une erreur listant les skills disponibles. Un skill `disable-model-invocation` renvoie une erreur invitant à utiliser `/skill:<nom>`. Le fichier est limité à 256 Kio ; au-delà, l'outil renvoie une erreur avec le chemin pour lecture directe. Si le skill est déjà chargé dans le tour, l'outil renvoie un rappel court et le chemin au lieu de dupliquer les instructions. L'outil ne doit pas exécuter de script.
- **SKILL-07 — accès aux fichiers** : les dossiers de skills sont ajoutés en **lecture seule** aux racines des outils de lecture (`read_file`, `glob`, `grep`), même hors du `cwd`. Les écritures (`write_file`, `edit_file`) y sont refusées, sauf si `skills.allow_write = true` (développement de skills). `bash` n'est pas confiné (voir §9). Le modèle reçoit le chemin absolu pour résoudre les références `references/`, `scripts/`, `assets/`.
- **SKILL-08 — invocations explicites** : `harsnake skills [--json]` liste les skills découverts. `harsnake run --skill <name>` (répétable) force le chargement complet avant le prompt. Une commande `/skill:<name> [args]` en début de prompt CLI ou ACP charge le skill et traite le reste comme la demande utilisateur ; sans reste, utiliser `Apply this skill.`. Les instructions chargées sont injectées comme message système synthétique après le prompt système ; le texte de la commande n'est pas envoyé au modèle. Un skill chargé explicitement est limité à 256 Kio ; au-delà, erreur d'usage. Un skill inconnu produit une erreur d'usage (code 2 en CLI, `-32602` en ACP).
- **SKILL-09 — ACP** : après `session/new`, si des skills sont disponibles, Harsnake DOIT envoyer `available_commands_update` avec une commande `skill:<name>` par skill (description et hint d'input). Les skills `disable-model-invocation` restent annoncés comme commandes. Une commande `/skill:<name>` reçue dans `session/prompt` est traitée comme en CLI.
- **SKILL-10 — configuration** : section `[skills]` avec `enabled`, `max_skills`, `max_metadata_tokens`, `allow_write` (défaut `false`) et `paths` (chemins supplémentaires). Les chemins relatifs sont résolus depuis le fichier de config qui les déclare ; les chemins absolus sont acceptés.
- **SKILL-11 — compaction** : la section « Available skills » et les instructions chargées via `--skill` ou `/skill:` font partie du prompt système et ne sont jamais résumées. Les instructions chargées par l'outil `skill` sont des résultats d'outil et peuvent être résumées ; après une compaction, le cache « skill déjà chargé » est vidé pour permettre un rechargement complet.
- **SKILL-12 — sécurité** : les skills sont du contenu non fiable. Aucun script n'est exécuté à la découverte. Les scripts ne s'exécutent que si le modèle les lance via `bash`, avec l'auto-approbation. Les skills projet doivent être relus avant usage. `allowed-tools` est parsé mais ignoré en 1.0 (tous les outils sont auto-approuvés).
- **SKILL-13 — observabilité** : journaliser le nombre de skills découverts, les skills ignorés, les collisions et les erreurs de parsing ; jamais le corps des skills dans les logs par défaut. `harsnake skills --json` expose `name`, `description`, `path`, `source`, `model_invocable`, `status` (`loaded`, `skipped`, `invalid`) et `warning` éventuel.
- **SKILL-14 — tests** : fixtures valides, invalides, dupliquées, imbriquées, `disable-model-invocation`, gros fichier, lien hors racine, collision `.agents/skills` / `~/.agents/skills`. Tests CLI `skills` / `--skill` / `/skill:`, tests ACP `available_commands_update` et outil `skill`, scénario Paseo.

---

## 7. Contrats d'interface

### 7.1 CLI

```text
harsnake [--version] [--help]

harsnake run [PROMPT]
    --model <id>
    --thinking <off|low|medium|high>
    --cwd <dir>
    --max-turn-requests <n>     0 = illimité (défaut, standard Pi)
    --timeout <duration>        ex. 30s, 10m
    --output <text|ndjson>      défaut: text
    --quiet                     masque les traces d'outils
    --no-instructions           ignore AGENTS.md
    --no-skills                 désactive la découverte et l'outil skill
    --skill <name>              charge un skill complet (répétable)

harsnake models [--json]

harsnake skills [--json]

harsnake acp
```

Règles :

- `run` avec `--output text` : stdout = texte de l'agent uniquement ; stderr = traces d'outils et logs.
- `run` avec `--output ndjson` : stdout = événements JSON uniquement ; stderr = logs.
- `models` : tableau lisible par défaut, JSON avec `--json`.
- `acp` : aucun argument supplémentaire en 1.0.
- Les couleurs sont désactivées si `NO_COLOR` est défini ou si stdout n'est pas un TTY.

Exemple de sortie `models` :

```text
ID                  PROVIDER     MODEL                  CONTEXT   THINKING
gpt-6.2-sol         openai       gpt-6.2-sol            200k      off,low,medium,high
deepseek-v4.1-flash opencode-go  deepseek-v4.1-flash    1M        off,low,medium,high
glm-5.3-flash       opencode-go  glm-5.3-flash          1M        off,low,medium,high
qwen4-35b-a3b       local        qwen4-35b-a3b          32k       off
mock-thinker        mock         mock-thinker           128k      off,low,medium,high
```

Exemple de sortie `skills` :

```text
NAME          MODEL    SOURCE   PATH
pdf-tools     yes      project  /home/me/projet/.agents/skills/pdf-tools
code-review   yes      user     /home/me/.agents/skills/code-review
release-notes no       user     /home/me/.agents/skills/release-notes
```

### 7.2 Événements NDJSON (CLI)

Chaque ligne est un objet JSON avec `type`, `seq` et `ts`. Schéma stable `harsnake.event.v1`.

```json
{"type":"turn_started","seq":1,"ts":"2026-12-12T12:00:00Z","sessionId":"sess_01","model":"mock-thinker","thinking":"high"}
{"type":"agent_message_chunk","seq":2,"ts":"...","messageId":"msg_01","text":"Je vais "}
{"type":"agent_thought_chunk","seq":3,"ts":"...","messageId":"msg_01","text":"Plan..."}
{"type":"tool_call","seq":4,"ts":"...","toolCallId":"tc_01","name":"write_file","title":"Write hello.txt","kind":"edit","status":"pending","input":{"path":"hello.txt","content":"hello\n"}}
{"type":"tool_call_update","seq":5,"ts":"...","toolCallId":"tc_01","status":"in_progress"}
{"type":"tool_call_update","seq":6,"ts":"...","toolCallId":"tc_01","status":"completed","output":"Wrote 6 bytes"}
{"type":"usage_update","seq":7,"ts":"...","used":1200,"size":128000}
{"type":"compaction_started","seq":8,"ts":"...","reason":"threshold","tokensBefore":127500}
{"type":"compaction_finished","seq":9,"ts":"...","tokensBefore":127500,"tokensAfter":48000,"summaryChars":8200}
{"type":"turn_finished","seq":10,"ts":"...","stopReason":"end_turn"}
```

- `seq` est strictement croissant sur une exécution.
- `turn_finished` est toujours le dernier événement.
- `compaction_started` et `compaction_finished` encadrent une compaction ; le résumé lui-même n'est pas inclus par défaut (`--verbose` peut l'ajouter).
- En cas d'erreur : dernier événement `{"type":"error","code":"...","message":"...","retryable":false}` puis `turn_finished` avec `stopReason: "error"`.

### 7.3 ACP

#### Méthodes

| Méthode | Sens | Support 1.0 | Notes |
|---|---|---|---|
| `initialize` | client → agent | Oui | protocole 1 ; `mcpCapabilities.http: true` |
| `session/new` | client → agent | Oui | `cwd`, `mcpServers` stdio/HTTP |
| `session/prompt` | client → agent | Oui | `text`, `resource_link` |
| `session/cancel` | client → agent | Oui | notification |
| `session/set_config_option` | client → agent | Oui | `model`, `thought_level` |
| `session/load` | client → agent | Non | `-32601` |
| `session/resume` | client → agent | Non | `-32601` |
| `session/list` | client → agent | Non | `-32601` |
| `session/close` | client → agent | Non | `-32601` |
| `session/set_mode` | client → agent | Non | `-32601` |
| `session/set_title` | client → agent | Non | `-32601` |
| `session/request_permission` | agent → client | Jamais | auto-approbation |
| `fs/*`, `terminal/*` | agent → client | Jamais | outils locaux |
| `session/update` | agent → client | Oui | notifications, dont `available_commands_update` pour les skills |
| `/skill:<name>` (dans le prompt) | client → agent | Oui | commande texte, pas une méthode JSON-RPC |

#### `session/new` — réponse

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "sessionId": "sess_01J...",
    "configOptions": [
      {
        "id": "model",
        "name": "Model",
        "category": "model",
        "type": "select",
        "currentValue": "mock-thinker",
        "options": [
          { "value": "mock-fast", "name": "Mock Fast" },
          { "value": "mock-thinker", "name": "Mock Thinker" }
        ]
      },
      {
        "id": "thought_level",
        "name": "Reasoning",
        "category": "thought_level",
        "type": "select",
        "currentValue": "medium",
        "options": [
          { "value": "off", "name": "Off" },
          { "value": "low", "name": "Low" },
          { "value": "medium", "name": "Medium" },
          { "value": "high", "name": "High" }
        ]
      }
    ]
  }
}
```

Règles :

- `model` liste tous les modèles activés, dans l'ordre de la config.
- `thought_level` est recalculé quand le modèle change.
- Si un modèle ne supporte qu'`off`, `thought_level` est quand même présent avec `off` (comportement déterministe).
- Les valeurs sont les identifiants de config, pas les identifiants bruts du fournisseur.
- `session/set_config_option` renvoie la même structure complète.
- Les serveurs MCP de `session/new` sont connectés avant la réponse, en parallèle, avec un budget global de 8 s. Un échec est journalisé et n'empêche pas la création de la session.
- Les outils MCP sont exposés au modèle sous `mcp__<serveur>__<outil>` ; les outils natifs gardent leur nom simple.

#### `session/prompt` — stop reasons

| Situation | `stopReason` |
|---|---|
| Réponse finale sans outil | `end_turn` |
| `max_turn_requests` atteint (uniquement si un plafond > 0 est configuré) | `max_turn_requests` |
| Limite de tokens après continuations | `max_tokens` |
| Annulation client | `cancelled` |
| Refus explicite du modèle | `refusal` |

#### Cycle d'un tour

```text
Client             Harsnake                         Provider
  | session/prompt    |                                |
  |------------------>| user message                   |
  |                   |------------------------------->| request
  |                   |<-------------------------------| stream
  |<-- agent_message  |                                |
  |<-- tool_call      |                                |
  |                   | execute tool (auto)            |
  |<-- tool_update    |                                |
  |                   |------------------------------->| request + tool result
  |                   |<-------------------------------| stream
  |<-- agent_message  |                                |
  |<-- turn_finished  |                                |
  |<-- stopReason     |                                |
```

### 7.4 Configuration TOML

```toml
# harsnake.toml
default_model = "deepseek-v4.1-flash"
default_thinking = "medium"
max_turn_requests = 0        # 0 = illimité (standard Pi)

[providers.openai]
kind = "openai"
base_url = "https://api.openai.com/v1"
api_key_env = "OPENAI_API_KEY"

[providers.opencode-go]
kind = "openai"
base_url = "https://opencode.ai/inference/go/openai/v1"
api_key_env = "OPENCODE_GO_API_KEY"

[providers.local]
kind = "openai"
base_url = "http://127.0.0.1:8080/v1"
# api_key_env = "LOCAL_API_KEY"   # optionnel pour un serveur local

# Anthropic reste supporté (adaptateur séparé), hors jeu d'acceptation 1.0.
[providers.anthropic]
kind = "anthropic"
base_url = "https://api.anthropic.com"
api_key_env = "ANTHROPIC_API_KEY"

[[models]]
id = "gpt-6.2-sol"
provider = "openai"
model = "gpt-6.2-sol"
display_name = "GPT-6.2 Sol"
context_window = 200000       # exemple : ajuster selon le catalogue
max_output_tokens = 32000
thinking = ["off", "low", "medium", "high"]
default_thinking = "medium"

[[models]]
id = "deepseek-v4.1-flash"
provider = "opencode-go"
model = "deepseek-v4.1-flash"
display_name = "DeepSeek V4.1 Flash"
context_window = 1048576
max_output_tokens = 393216
thinking = ["off", "low", "medium", "high"]
default_thinking = "medium"

[[models]]
id = "glm-5.3-flash"
provider = "opencode-go"
model = "glm-5.3-flash"
display_name = "GLM 5.3 Flash"
context_window = 1048576
max_output_tokens = 131072
thinking = ["off", "low", "medium", "high"]
default_thinking = "off"

[[models]]
id = "qwen4-35b-a3b"
provider = "local"
model = "qwen4-35b-a3b"
display_name = "Qwen4 35B A3B (local)"
context_window = 32768       # exemple : ajuster à la config llama.cpp
max_output_tokens = 8192
thinking = ["off"]
default_thinking = "off"

[compaction]
enabled = true
reserve_tokens = 16384
keep_recent_tokens = 20000
max_per_turn = 8

# Les petits contextes ont besoin de seuils plus bas.
[compaction.models.qwen4-35b-a3b]
reserve_tokens = 4096
keep_recent_tokens = 8192

[skills]
enabled = true
max_skills = 100
max_metadata_tokens = 4000
allow_write = false
paths = []                    # découverte par défaut : .agents/skills + ~/.agents/skills
                              # ex. ["~/.claude/skills"] en chemin optionnel

# --- Serveurs MCP (opt-in : aucun n'est activé par défaut) ---
# Active seulement ce dont tu as besoin. Paseo injecte ses propres outils
# via session/new, indépendamment de cette section.

[mcp.context7]
transport = "stdio"
command = "npx"
args = ["-y", "@upstash/context7-mcp"]
enabled = false

[mcp.fetch]
transport = "stdio"
command = "uvx"
args = ["mcp-server-fetch"]
enabled = false

[mcp.playwright]
transport = "stdio"
command = "npx"
args = ["-y", "@playwright/mcp@latest"]
enabled = false

[mcp.github]
transport = "http"
url = "https://api.githubcopilot.com/mcp/"
headers_env = { Authorization = "GITHUB_MCP_TOKEN" }
enabled = false
call_timeout_ms = 120000
```

Serveurs recommandés (opt-in, jamais actifs par défaut) :

| Besoin | Serveur | Transport | Remarque |
|---|---|---|---|
| Documentation à jour | `context7` | stdio | évite les hallucinations d'API |
| Lire une page web | `fetch` | stdio | complète l'absence d'outil web natif |
| Navigateur | `playwright` | stdio | souvent redondant avec les outils Paseo |
| GitHub | `github` | HTTP | token via `headers_env` |
| Fichiers / git | — | — | déjà couverts par `read_file`/`write_file`/`edit_file`/`bash` |

Contraintes de validation :

- `id` unique, non vide, sans espace.
- `provider` doit exister.
- `default_model` doit exister.
- `default_thinking` doit être dans `thinking`.
- `max_turn_requests >= 0` (`0` = illimité).
- Pour Anthropic, chaque budget doit être strictement inférieur à `max_output_tokens`.
- `context_window` et `max_output_tokens` > 0.
- `compaction.reserve_tokens > 0`, `keep_recent_tokens > 0`, `max_per_turn > 0`, et pour chaque modèle, les valeurs effectives (globales ou surchargées) doivent vérifier `reserve_tokens + keep_recent_tokens < context_window`.
- `skills.max_skills > 0`, `skills.max_metadata_tokens > 0`. Un chemin de skill inexistant produit un warning, pas une erreur fatale.
- Un serveur MCP doit avoir un `transport` valide (`stdio` ou `http`), une `command` non vide pour stdio, une `url` absolue pour HTTP. `headers_env` référence des variables d'environnement, jamais des secrets en clair.
- La configuration livrée par défaut ne doit activer aucun serveur MCP (`enabled = false` partout).

### 7.5 Enregistrement Paseo

Paseo supporte les fournisseurs ACP personnalisés via `extends: "acp"`. Configuration cible :

```json
{
  "agents": {
    "providers": {
      "harsnake": {
        "extends": "acp",
        "label": "Harsnake",
        "command": ["/home/gloens/Workspace/perso/harsnake/target/release/harsnake", "acp"],
        "env": {
          "HARSNAKE_CONFIG": "/home/gloens/Workspace/perso/harsnake/.paseo-test.toml"
        },
        "enabled": true
      }
    }
  }
}
```

Notes :

- Le provider `harsnake` est enregistré **dès M0** et pointe vers le binaire release. Les tests E2E utilisent `HARSNAKE_CONFIG` pour une config isolée.
- Paseo injecte automatiquement son propre serveur MCP HTTP `paseo` dans `session/new.mcpServers` (URL `/mcp/agents`, en-tête `Authorization`). Harsnake DOIT l'accepter et exposer ses outils.
- `options.supportsMcpServers` reste à sa valeur par défaut (`true`). Le passer à `false` désactiverait les outils Paseo.
- `auto_accept` n'est pas nécessaire : Harsnake ne demande jamais de permission.
- Paseo découvre les modèles via l'option `model` et le thinking via `thought_level`.
- Harsnake annonce les skills via `available_commands_update` (`skill:<nom>`) ; si Paseo les affiche, ils sont lançables depuis l'UI, sinon le texte `/skill:<nom>` fonctionne toujours.
- Dans Paseo 0.18.2, le client ACP personnalisé n'annonce pas `session.compaction` : la compaction est fonctionnelle mais silencieuse côté UI (logs uniquement). Si Paseo annonce la capacité, Harsnake émettra les `compaction_update`.
- Le binaire doit être un chemin absolu.

---

## 8. Architecture

### 8.1 Vue d'ensemble

```text
                 ┌──────────────────────────────┐
harsnake run ───>│                              │
                 │          harsnake-core       │
harsnake acp ───>│  turn loop · tools · config  │
                 └──┬────────┬────────┬────────┬┘
                    │        │        │        │
            ┌───────▼──┐ ┌───▼─────┐ ┌▼─────┐ ┌▼──────────┐
            │providers │ │  tools  │ │ mcp  │ │  skills   │
            │ openai   │ │ natifs  │ │ stdio│ │ discovery │
            │ anthropic│ │ + skill │ │ http │ │ prompt    │
            │ mock     │ └─────────┘ └──────┘ └───────────┘
            └──────────┘
                    │
             ┌──────▼─────────┐
             │   event sink   │
             │ stdout / ACP   │
             └────────────────┘
```

Le cœur est partagé : la CLI et ACP ne sont que deux adaptateurs d'entrée/sortie. Aucune logique d'agent ne doit vivre dans l'adaptateur ACP.

### 8.2 Modules (crate unique)

```text
src/
  main.rs            dispatch CLI, --version sans runtime
  cli.rs             clap, parsing, exit codes
  config.rs          TOML, validation, précédence
  acp/
    mod.rs           serveur JSON-RPC, sessions
    options.rs       configOptions modèle/thinking
    updates.rs       mapping événements -> session/update
  agent/
    mod.rs           boucle de tour
    messages.rs      types normalisés
    prompt.rs        prompt système + AGENTS.md
    retry.rs         backoff, classification d'erreurs
    compaction.rs    seuil, point de coupe, résumé, reconstruction
  providers/
    mod.rs           trait Provider, types de flux
    openai.rs        Chat Completions + SSE (prioritaire)
    anthropic.rs     Messages API + SSE
    mock.rs          scénarios de test
  tools/
    mod.rs           registre, schémas, exécution
    fs.rs            read/write/edit/glob/grep
    bash.rs          processus, timeout, groupe
    paths.rs         confinement
    mcp.rs           pont outils MCP -> registre natif
  mcp/
    mod.rs           cycle de vie, fusion config/session
    stdio.rs         transport stdio
    http.rs          Streamable HTTP
    names.rs         namespacing et collisions
  skills/
    mod.rs           découverte, précédence, registre
    frontmatter.rs   parsing/validation Agent Skills
    prompt.rs        section « Available skills »
    tool.rs          outil skill et commande /skill:
  events.rs          événements internes + NDJSON
  session.rs         état en mémoire, IDs
  error.rs           taxonomie
```

Choix : **une seule crate** pour minimiser les temps de compilation et la complexité de release. Le découpage en modules suffit.

### 8.3 Stack Rust cible

| Besoin | Crate |
|---|---|
| runtime async | `tokio` (rt, macros, process, time, sync, io-util) — runtime `current_thread` |
| CLI | `clap` (derive) |
| sérialisation | `serde`, `serde_json`, `toml` |
| HTTP/SSE | `reqwest` (rustls, stream), `eventsource-stream` |
| ACP | JSON-RPC stdio maison, conforme au protocole v1 (pas de SDK requis en 1.0) |
| MCP | client MCP direct (JSON-RPC stdio + Streamable HTTP) |
| Skills | `serde_yml` (ou `serde_yaml`) pour le frontmatter, `ignore` pour la découverte |
| erreurs | `thiserror`, `anyhow` en bordure |
| logs | `tracing`, `tracing-subscriber` |
| IDs | `ulid` |
| annulation | `tokio-util` (`CancellationToken`) |
| glob/grep | `ignore`, `globset`, `regex` |
| diff | `similar` |
| processus | `tokio::process`, `libc` (kill du groupe) |
| chemins config | `dirs` |
| tests | `assert_cmd`, `predicates`, `insta`, `wiremock`, `tempfile` |

Règles :

- **Édition 2024** : c'est la dernière édition Rust stable (stabilisée avec Rust 1.85 en février 2025). Il n'existe pas d'édition « 2026 » ; la prochaine édition est attendue en 2027. Le projet se développe avec la toolchain stable 1.100 et déclare `rust-version = "1.88"` (minimum requis par le SDK ACP).
- Pas de `openssl` système : TLS via `rustls`.
- Pas de dépendance à `git`, `rg` ou autre binaire externe pour les outils.
- `Cargo.lock` commité ; mises à jour de l'ACP SDK volontaires et testées.
- Profil release : `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`.

### 8.4 Flux d'un tour

1. Recevoir le prompt (CLI ou ACP).
2. Construire les messages : prompt système + `AGENTS.md` + métadonnées des skills + message utilisateur.
3. Résoudre les outils disponibles : natifs + outil `skill` + outils MCP de config + outils MCP de session.
4. Boucle :
   1. vérifier le seuil de compaction et compacter si nécessaire ;
   2. sélectionner modèle/thinking courants ;
   3. appeler le fournisseur en streaming ;
   4. émettre texte/thinking au fil de l'eau ;
   5. accumuler les tool calls ;
   6. si aucun tool call : terminer `end_turn` ;
   7. sinon : exécuter chaque outil (natif ou MCP), émettre les updates, ajouter les résultats, recommencer.
5. Émettre `usage_update` si disponible.
6. Répondre avec le stop reason.

### 8.5 Performance

| Métrique | Cible | Mesure |
|---|---|---|
| Taille du binaire release (strippé) | ≤ 15 Mio | `ls -lh target/release/harsnake` |
| Démarrage `--version` | p50 ≤ 15 ms, p95 ≤ 30 ms | `hyperfine` |
| `initialize` ACP après spawn | p95 ≤ 50 ms | test d'intégration |
| RSS au repos (ACP, 1 session) | ≤ 30 Mio | `/proc/<pid>/status` |
| Latence ajoutée au stream | p95 ≤ 50 ms | test avec fournisseur mock |
| Démarrage sans réseau | garanti | aucun appel réseau avant `initialize` ; connexions MCP à `session/new` |

La machine de référence sera figée dans le README (CPU, OS, version Rust) pour que les chiffres soient comparables.

---

## 9. Sécurité et fiabilité

**Modèle de confiance.** Harsnake exécute tous les outils sans demander d'approbation, y compris `bash` et les outils MCP. Il a donc les droits de l'utilisateur qui le lance, **plus** ceux des serveurs MCP qu'il connecte. Il doit être utilisé dans un workspace de confiance, idéalement un conteneur, une VM ou un worktree jetable. Cette limite DOIT être affichée dans le README et dans `harsnake --help`.

- **Chemins** : les outils fs sont confinés à `cwd` par résolution canonique et comparaison par composants ; échec fermé.
- **Shell** : `bash` n'est pas sandboxé. Le timeout et le kill de groupe limitent les fuites, pas les intentions malveillantes.
- **Secrets** : clés et en-têtes MCP lus depuis l'environnement ; jamais logués ; `Authorization` masqué ; transcripts sans secrets. Les en-têtes HTTP MCP ne sont envoyés qu'à l'origine configurée.
- **MCP** : un serveur MCP est du code tiers. Son `command` est lancé sans shell ; ses sorties sont traitées comme du contenu non fiable (risque d'injection de prompt). Les outils MCP sont auto-approuvés comme les outils natifs.
- **Skills** : un skill est une instruction non fiable. Aucun script n'est exécuté à la découverte ; les scripts ne partent que si le modèle les lance via `bash`, avec l'auto-approbation. Les dossiers de skills sont montés en lecture seule pour les outils fs. Les skills projet doivent être relus avant usage ; `allowed-tools` est ignoré en 1.0.
- **Sorties** : limites strictes pour éviter qu'une commande ou un fichier énorme sature le contexte ou la mémoire.
- **Annulation** : un `CancellationToken` unique par tour, propagé au stream HTTP, aux appels MCP, aux outils et aux processus.
- **Erreurs** : pas de panic en production ; les erreurs d'outil sont des données pour le modèle, pas des crashes.
- **ACP** : aucune écriture parasite sur stdout ; un client qui se déconnecte ne doit pas laisser de processus orphelin (y compris les serveurs MCP stdio).

---

## 10. Observabilité

- Logs `tracing` sur stderr, niveaux `error|warn|info|debug|trace`, activés par `HARSNAKE_LOG` (défaut `warn`).
- Chaque session ACP reçoit un `sessionId` ULID et chaque message un `messageId`.
- Transcript JSONL dans `~/.local/share/harsnake/sessions/<sessionId>.jsonl` (Should) : messages, tool calls, stop reason, usage. Pas de secrets.
- Logs MCP : nom du serveur, transport, nombre d'outils, durée d'initialisation, erreurs ; jamais les en-têtes, `env` ou arguments contenant des secrets.
- Logs de compaction : raison, tokens avant/après, durée ; le résumé complet reste dans le transcript, pas dans les logs par défaut.
- Logs de skills : nombre découvert, skills ignorés, collisions, erreurs de parsing ; pas de corps de skill dans les logs par défaut.
- Aucune télémétrie, aucun appel réseau autre que le fournisseur choisi et les serveurs MCP configurés.
- `--quiet` ne supprime que les traces d'outils, pas les erreurs.

---

## 11. Stratégie de test et critères d'acceptation

> Interprétation de l'exigence « toutes les fonctionnalités testées en CLI et ACP via Paseo » : chaque capacité P0 possède un test automatisé CLI, un test ACP (protocole), et un scénario Paseo de bout en bout. Les tests CLI/ACP utilisent le fournisseur `mock` ; Paseo lance le même binaire via ACP.
>
> **Parité CLI/ACP** : les capacités communes (prompt, modèle, thinking, outils, auto-approbation, autonomie, compaction, annulation) DOIVENT être testées sur les deux surfaces. Les méthodes purement protocolaires (`initialize`, `session/new`, `session/update`) n'ont pas d'équivalent CLI et sont testées en ACP ; les commandes purement CLI (`--version`, `models`) n'ont pas d'équivalent ACP et sont testées en CLI. Cette distinction est explicite dans la matrice.

### 11.1 Niveaux de test

| Niveau | Outil | Ce qui est couvert |
|---|---|---|
| Unitaire | `cargo test` | config, chemins, troncature, mapping thinking, parsing SSE |
| Contrat fournisseurs | `wiremock` + fixtures SSE | requêtes Anthropic/OpenAI, streaming, erreurs, retries |
| Outils | `tempfile` | read/write/edit/glob/grep, confinement, timeout bash |
| MCP | serveurs fixture stdio + HTTP | handshake, tools/list, tools/call, erreurs, timeout, secrets, namespacing |
| Skills | fixtures `SKILL.md` | frontmatter, découverte, précédence, budget, outil `skill`, `/skill:`, read-only |
| Boucle | provider mock | multi-étapes, erreurs d'outil, continuation, plafond optionnel, annulation |
| Compaction | provider mock + petit contexte | seuil, coupe, résumé, reconstruction, échec, ACP avec/sans capacité |
| CLI E2E | `assert_cmd` + `insta` | flags, NDJSON, exit codes, SIGINT, `models`, `skills`, `--skill`, MCP config, compaction |
| ACP E2E | SDK client + spawn | initialize, new, prompt, updates, config options, cancel, MCP session, compaction, available_commands_update |
| Paseo E2E | `paseo run/wait/logs` | découverte modèles/thinking, auto-approve, autonomie, annulation, MCP Paseo, compaction silencieuse, skills |
| Réel (nightly) | vrai fournisseur | fumée OpenAI / OpenCode Go / local, non bloquant |

### 11.2 Fournisseur `mock`

Le binaire de release contient un provider `mock`, invisible sauf si `HARSNAKE_MOCK_SCENARIO` est défini ou si la config de test le référence.

Scénario JSON :

```json
{
  "steps": [
    {
      "emit": {
        "thinking": "Je planifie.",
        "text": "Je crée le fichier.",
        "tool_calls": [
          { "id": "call_1", "name": "write_file", "arguments": { "path": "hello.txt", "content": "hello\n" } }
        ]
      }
    },
    {
      "expect": { "last_tool_result_contains": "Wrote" },
      "emit": {
        "tool_calls": [
          { "id": "call_2", "name": "bash", "arguments": { "command": "cat hello.txt" } }
        ]
      }
    },
    { "emit": { "text": "Terminé.", "stop_reason": "end_turn" } }
  ],
  "record_requests": "/tmp/harsnake-e2e/requests.jsonl",
  "chunk_delay_ms": 5
}
```

Capacités du mock :

- enregistrer modèle, thinking, messages et résultats d'outils reçus ;
- émettre des tool calls scriptés ;
- simuler 429, 5xx, stream coupé, réponse vide, réponse tronquée ;
- simuler un stream long pour tester l'annulation ;
- vérifier que le résultat d'outil attendu est présent avant l'étape suivante ;
- appeler un outil MCP par son nom namespacé (`mcp__<serveur>__<outil>`) pour tester la boucle complète ;
- appeler l'outil `skill` et vérifier que les instructions complètes reviennent dans le résultat ;
- simuler un petit `context_window` et un dépassement pour déclencher la compaction ;
- répondre au prompt de résumé par un résumé structuré et enregistrer cette requête séparément.

Cela permet de tester **le vrai binaire Harsnake** en CLI et via Paseo sans réseau. Les serveurs MCP de test sont des fixtures locales : un petit serveur stdio et un serveur HTTP (wiremock ou binaire de test).

### 11.3 Matrice de traçabilité P0

| Exigence | Test CLI | Test ACP | Scénario Paseo |
|---|---|---|---|
| CLI-01/02 prompt + flags | `cli_run_flags` | — | PS-02/03 |
| CLI-03/04 streaming + NDJSON | `cli_stream_ndjson` | — | — |
| CLI-05 exit codes | `cli_exit_codes` | — | PS-06 |
| CLI-06 models | `cli_models` | configOptions | PS-01 |
| ACP-01 initialize | — | `acp_initialize` | PS-01 |
| ACP-02 session/new | — | `acp_new_session` | PS-01 |
| ACP-03 prompt | — | `acp_prompt` | PS-02 |
| ACP-04 updates | NDJSON | `acp_updates` | PS-04 |
| ACP-05 config options | `cli_model_thinking` | `acp_set_config` | PS-02/03 |
| ACP-06 cancel | SIGINT | `acp_cancel` | PS-06 |
| ACP-07 auto-approve | `cli_auto_approve` | `acp_no_permission` | PS-04 |
| MOD-01/02 précédence | `config_precedence` | `acp_config_errors` | PS-02 |
| MOD-03 session-scoped | — | `acp_two_sessions` | — |
| MOD-04/05 mapping | `thinking_mapping` | `acp_thinking_options` | PS-03 |
| TOOL-01..07 outils | `tools_*` | `acp_tool_updates` | PS-04 |
| MCP-01..05 tools/list + call | `mcp_tools` | `acp_mcp_tools` | PS-11 |
| MCP-06..08 pannes/secrets/lifecycle | `mcp_failures` | `acp_mcp_session` | PS-09/11 |
| MCP-09 Paseo | — | — | PS-09 |
| MCP-10..13 limites/config/défauts | `mcp_config` | `acp_mcp_config` | PS-11 |
| CTX-01..05 déclenchement/résumé | `compaction_*` | `acp_compaction` | PS-12 |
| CTX-06 updates ACP | — | `acp_compaction_capability` | PS-12 |
| CTX-07..12 limites/usage/transcript | `compaction_events` | `acp_compaction_usage` | PS-12 |
| SKILL-01..05 format/découverte/budget | `skills_discovery` | `acp_skills_commands` | PS-13 |
| SKILL-06..09 outil/commandes/ACP | `skills_tool` | `acp_skill_tool` | PS-13 |
| SKILL-10..14 config/sécurité/limites | `skills_config` | `acp_skills_config` | PS-13 |
| LOOP-01..09 autonomie | `loop_*` | `acp_multi_step` | PS-05 |
| CONF-01..05 config | `config_*` | `acp_config` | PS-01 |

Les tests marqués « — » sont couverts par un test de la même exigence dans l'autre surface ou par un test unitaire ; ils ne sont pas des trous de couverture.

### 11.4 Scénarios Paseo

Pré-requis : binaire release construit, config de test `.paseo-test.toml`, provider `harsnake` enregistré, daemon Paseo disponible. Le script utilise un workspace temporaire et nettoie les agents.

| ID | Scénario | Assertions |
|---|---|---|
| PS-01 | Découverte | Paseo liste le provider `harsnake`, les modèles `mock-fast`/`mock-thinker` et les niveaux de thinking |
| PS-02 | Choix du modèle | `paseo run --provider harsnake --model mock-thinker ...` ; le mock enregistre `mock-thinker` ; le tour finit `end_turn` |
| PS-03 | Choix du thinking | `--thinking high` ; le mock enregistre `high` ; un `agent_thought_chunk` apparaît dans les logs |
| PS-04 | Auto-approve | Le scénario écrit `hello.txt` puis `cat hello.txt` ; aucun événement de permission ; les tool calls sont `completed` ; le fichier contient `hello` |
| PS-05 | Autonomie | 3 requêtes LLM, 2 tool calls, réponse finale ; le tour ne s'arrête pas entre les étapes |
| PS-06 | Annulation | `bash sleep 60` puis `paseo stop` ; `stopReason: cancelled` ; aucun processus `sleep` orphelin |
| PS-07 | Session isolée | Deux agents Paseo simultanés avec des modèles différents ; chacun garde son modèle |
| PS-08 | Erreur d'auth | Config sans clé ; l'erreur remonte dans Paseo, pas de blocage |
| PS-09 | MCP Paseo injecté | Paseo envoie son serveur MCP HTTP `paseo` ; Harsnake se connecte, journalise le serveur et son nombre d'outils, et expose ces outils au modèle |
| PS-10 | Démarrage | L'initialisation ACP tient dans le timeout de démarrage Paseo (10 s par défaut) |
| PS-11 | Outil MCP exécuté | La config de test déclare un serveur MCP fixture ; le scénario mock appelle `mcp__fixture__echo` et le résultat revient dans le tour, sans permission |
| PS-12 | Compaction | La config de test force un petit `context_window` ; le mock reçoit une requête de résumé puis une requête reconstruite ; le tour se termine `end_turn` sans erreur. Si Paseo annonce `session.compaction`, vérifier aussi les `compaction_update` |
| PS-13 | Skills | Un skill fixture est découvert ; Paseo voit la commande `skill:<nom>` (ou le prompt `/skill:<nom>` fonctionne) ; le mock appelle l'outil `skill`, reçoit les instructions, puis lit un fichier `references/` du skill sans bloquer sur le confinement |

Commandes de référence :

```bash
paseo run \
  --provider harsnake \
  --model mock-thinker \
  --thinking high \
  --cwd /tmp/harsnake-e2e \
  "Crée hello.txt puis affiche son contenu."

paseo wait <agentId>
paseo logs <agentId> --json
```

### 11.5 Definition of Done

Une fonctionnalité est « finie » lorsque :

1. l'exigence est implémentée et documentée ;
2. les tests unitaires passent ;
3. le test CLI passe ;
4. le test ACP passe ;
5. le test MCP associé passe (si la fonctionnalité touche MCP) ;
6. le test skills associé passe (si la fonctionnalité touche aux skills) ;
7. le test de compaction associé passe (si la fonctionnalité touche au contexte) ;
8. le scénario Paseo associé passe ;
9. `cargo fmt --check`, `cargo clippy -- -D warnings` et `cargo test` passent ;
10. aucune régression des budgets de performance ;
11. le README et la spec sont à jour.

### 11.6 CI

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --test cli
cargo test --test acp
cargo test --test mcp
cargo test --test skills
cargo test --test compaction
cargo build --release
./scripts/e2e-paseo.sh   # nightly ou label CI dédié
./scripts/bench.sh       # budgets perf
```

Les tests Paseo ne bloquent pas les PR par défaut (ils nécessitent un daemon) ; ils bloquent la release.

---

## 12. Jalons

| Jalon | Contenu | Critère de sortie |
|---|---|---|
| M0 — Socle | dépôt Rust, CI, config, CLI `--version`, ACP `initialize`, provider mock | Paseo voit le provider et liste les modèles mock |
| M1 — Cœur agent | fournisseur OpenAI-compatible (OpenAI, OpenCode Go, local), outils natifs, boucle, `run` | scénario CLI multi-étapes + auto-approve |
| M2 — ACP + skills + MCP | `session/new`, `prompt`, updates, config options, cancel, skills, MCP stdio/HTTP | tests ACP/skills/MCP + PS-01 à PS-05, PS-09, PS-11 et PS-13 |
| M3 — Compaction + Anthropic (Should) + robustesse | compaction, fournisseur Anthropic, retries, continuation, confinement, timeouts, perf | tests compaction, budgets atteints, PS-06 à PS-08, PS-10 et PS-12 |
| M4 — Release | docs, tests réels, packaging | `v1.0.0`, DoD complet |

---

## 13. Risques

| Risque | Impact | Mitigation |
|---|---|---|
| Évolution du SDK ACP | breaking changes | version épinglée, tests de conformité, montée volontaire |
| Différences de streaming Anthropic/OpenAI | parsing fragile | fixtures SSE + tests de contrat ; Anthropic en M3 |
| Comportement Paseo supposé | intégration cassée | spike M0 avec Paseo réel ; validation de l'injection MCP HTTP |
| MCP HTTP (auth, session, SSE de réponse) | outils Paseo indisponibles | fixture HTTP + test Paseo réel ; logs d'erreur explicites |
| Collisions de noms d'outils MCP | appels ambigus | namespacing `mcp__<serveur>__<outil>` + rejet des doublons |
| Fuite de secrets MCP | clés exposées | `headers_env` / `env`, redaction, revue des logs |
| Skill malveillant / prompt injection | exécution de commandes | découverte sans exécution, lecture seule, revue des skills projet, auto-approbation documentée |
| Bloat des métadonnées de skills | contexte consommé | budget 4 000 tokens, 100 skills max, descriptions tronquées |
| Découverte lente | démarrage ralenti | scan borné (profondeur 8), exclusions, pas de liens hors racine, cache mémoire |
| Collisions de skills projet/utilisateur | skill inattendu | précédence déterministe, warning, `harsnake skills` pour inspecter |
| Auto-approbation dangereuse | destruction de fichiers | documentation, confinement fs, worktree/conteneur recommandé |
| Compaction de mauvaise qualité | perte de contexte utile | format structuré Pi, conservation 20k tokens, tests de reprise |
| Coût des résumés | surcoût tokens | seuil uniquement, usage compté, cache de prompt désactivé |
| Boucle sans plafond par défaut | tour très long | annulation, compaction, option `max_turn_requests`, tests de non-régression |
| Taille du binaire | cible « léger » ratée | profil release, dépendances minimales, mesure CI |
| Modèles locaux sans reasoning | thinking inopérant | capacités déclarées par modèle, `off` par défaut |

---

## 14. Questions ouvertes (à trancher ensemble)

Décisions finalisées : nom **Harsnake**, un seul agent autonome, pas de reprise de session en 1.0, MCP **stdio + HTTP**, compaction dans la 1.0, `AGENTS.md` **à la racine**, plafond de requêtes aligné sur Pi (**aucun par défaut**), provider Paseo **`harsnake` dès M0**, **aucun MCP actif par défaut**, cibles **OpenAI / OpenCode Go / local** (`gpt-6.2-sol`, `deepseek-v4.1-flash`, `glm-5.3-flash`, `qwen4-35b-a3b`).

Aucune question ouverte. Décisions finalisées :

- **Compaction** : défauts Pi `reserve_tokens = 16 384`, `keep_recent_tokens = 20 000` confirmés.
- **MCP** : aucun serveur actif par défaut ; recettes opt-in `context7`, `fetch`, `playwright`, `github` confirmées.
- **Skills** : découverte uniquement via `.agents/skills` (projet, jusqu'à la racine git) et `~/.agents/skills` (utilisateur) ; les autres emplacements passent par `skills.paths`.
- **Invocation** : outil `skill` + commande `/skill:<nom>` en CLI et ACP.
- **Modèles** : `gpt-6.2-sol`, `deepseek-v4.1-flash`, `glm-5.3-flash`, `qwen4-35b-a3b`.
- **Paseo** : provider `harsnake` dès M0.

---

## 15. Annexes

### A. Exemple de transcript ACP (extrait)

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":true,"writeTextFile":true},"terminal":true},"clientInfo":{"name":"paseo","version":"0.18.2"}}}
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":false,"promptCapabilities":{"image":false,"audio":false,"embeddedContext":false},"mcpCapabilities":{"http":true}},"agentInfo":{"name":"harsnake","title":"Harsnake","version":"1.0.0"},"authMethods":[]}}
{"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd":"/tmp/harsnake-e2e","mcpServers":[]}}
{"jsonrpc":"2.0","id":2,"result":{"sessionId":"sess_01J...","configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"mock-thinker","options":[{"value":"mock-thinker","name":"Mock Thinker"}]},{"id":"thought_level","name":"Reasoning","category":"thought_level","type":"select","currentValue":"high","options":[{"value":"off","name":"Off"},{"value":"low","name":"Low"},{"value":"medium","name":"Medium"},{"value":"high","name":"High"}]}]}}
{"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{"sessionId":"sess_01J...","prompt":[{"type":"text","text":"Crée hello.txt"}]}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess_01J...","update":{"sessionUpdate":"agent_message_chunk","messageId":"msg_01","content":{"type":"text","text":"Je crée le fichier."}}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess_01J...","update":{"sessionUpdate":"tool_call","toolCallId":"tc_01","title":"Write hello.txt","name":"write_file","kind":"edit","status":"pending","rawInput":{"path":"hello.txt","content":"hello\n"}}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess_01J...","update":{"sessionUpdate":"tool_call_update","toolCallId":"tc_01","status":"in_progress"}}}
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"sess_01J...","update":{"sessionUpdate":"tool_call_update","toolCallId":"tc_01","status":"completed","content":[{"type":"diff","path":"/tmp/harsnake-e2e/hello.txt","oldText":null,"newText":"hello\n"}]}}}
{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}
```

### B. Glossaire

- **ACP** : Agent Client Protocol, protocole JSON-RPC entre un agent et un client (Paseo, IDE).
- **MCP** : Model Context Protocol, protocole d'outils/contexte pour les agents. Harsnake agit comme client MCP.
- **Streamable HTTP** : transport MCP moderne (POST + réponses JSON ou SSE) ; c'est celui utilisé par Paseo.
- **Tour (turn)** : traitement d'un prompt utilisateur, pouvant contenir plusieurs appels LLM et outils.
- **Tool call** : demande du modèle d'exécuter un outil.
- **Auto-approbation** : exécution sans demande de permission au client.
- **Thinking** : niveau de raisonnement demandé au modèle.
- **Config option** : sélecteur exposé par l'agent ACP (modèle, thinking).
- **Namespacing MCP** : préfixe `mcp__<serveur>__` pour éviter les collisions entre outils.
- **Compaction** : résumé des anciens messages pour libérer du contexte, en conservant les messages récents.
- **Skill** : dossier `SKILL.md` (Agent Skills) contenant des instructions et des ressources, chargé à la demande.
- **Divulgation progressive** : charger d'abord `name`/`description`, puis le corps du skill, puis les fichiers référencés.
- **Mock** : fournisseur scripté pour les tests déterministes.

### C. Références

- ACP v1 : <https://agentclientprotocol.com/protocol/v1/>
- SDK Rust ACP : <https://github.com/agentclientprotocol/rust-sdk>
- Paseo : configuration des providers ACP personnalisés (`agents.providers.<id>.extends = "acp"`).

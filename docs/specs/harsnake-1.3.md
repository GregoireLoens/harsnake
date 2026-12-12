# Harsnake 1.3 — Spécification

> **Statut** : v0.2, décisions intégrées — prête pour implémentation
> **Date** : 2026-12-12
> **Portée** : Harsnake 1.3.0
> **Base** : Harsnake 1.1 (installation, self-update, README)

---

## 1. Résumé

Harsnake 1.3 ajoute trois capacités majeures, sans GUI ni TUI :

1. **Connexion provider façon Pi** : choisir un provider, un mode de connexion et une API, puis découvrir et choisir **tous les modèles** disponibles.
2. **Sous-agents** : déléguer une tâche à un agent enfant avec son propre contexte, son modèle/thinking, ses outils et son budget, puis récupérer son résultat.
3. **Vrais modes de thinking par modèle** : niveaux réels supportés par chaque modèle (`off` → `max`), mapping provider, budgets, raisonnement adaptatif et conservation des signatures.

La 1.3 conserve les principes de la 1.0 : un binaire Rust, CLI + ACP, auto-approbation, compaction, MCP et Agent Skills.

---

## 2. Périmètre

### 2.1 Must

| Domaine | Éléments |
|---|---|
| Providers | catalogue de providers, APIs `openai-completions`, `openai-responses`, `anthropic-messages`, `google-generative-ai` |
| Connexions | API key stockée/env/commande, local sans auth, headers custom, **OAuth** (OpenAI/ChatGPT, OpenRouter) |
| Découverte | catalogue built-in + découverte provider, cache, refresh, fallback offline |
| Sélection | provider + modèle `provider/model`, thinking réel du modèle, en CLI et ACP |
| Thinking | niveaux par modèle (`off`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max`), mapping, budgets, streaming |
| Sous-agents | profils, `spawn_agent` bloquant **et background**, cycle de vie complet, worktree |
| ACP | `configOptions` modèle groupés par provider, `thought_level` dynamique, tool calls subagent |
| Tests | catalogue, auth OAuth/API key, thinking, sous-agents, Paseo |

### 2.2 Should

- Credentials ambiants AWS Bedrock / Google Vertex.
- Exposition ACP des sessions enfants si le client annonce `subagents`.
- Commit automatique des changements appliqués (l'application reste dans le working tree).

### 2.3 Won't

- GUI, TUI, marketplace de providers, plugins de providers.
- Tous les providers de Pi dès la 1.3 (catalogue extensible, sous-ensemble built-in).
- Subagents récursifs illimités.
- Détachement de sous-agents après la fin du tour parent.
- Modification automatique des credentials système.
- Windows.

---

## 3. Décisions structurantes

| # | Décision | Proposition |
|---|---|---|
| D1 | Modèle de connexion | `provider` + `api` + `auth` + `base_url` + `models` découplés |
| D2 | Auth | API key (CLI/auth.json/env/commande), local **et OAuth** en Must |
| D3 | Catalogue | **les deux** : catalogue built-in versionné + découverte provider + overrides |
| D4 | Référence modèle | identifiant public `provider/model` ; alias courts seulement si uniques |
| D5 | Thinking | 7 niveaux Pi, `thinkingLevelMap` par modèle, budgets et adaptive |
| D6 | Sous-agents | `spawn_agent` bloquant et background, contexte neuf, profils, profondeur 2 |
| D7 | Parallélisme | plusieurs sous-agents en parallèle, max 4 actifs |
| D8 | Worktree | `isolation = "worktree"` + `agent_apply` **direct** dans le workspace parent |
| D9 | ACP | `configOptions.model` groupé par provider ; `thought_level` recalculé par modèle |
| D10 | Paseo | provider config standard, sans plugin/icône custom |

---

## 4. Providers et connexions

### 4.1 Modèle de données

```toml
[providers.opencode-go]
name = "OpenCode Go"
api = "openai-completions"
base_url = "https://opencode.ai/inference/go/openai/v1"
auth = "api_key"
auth_env = "OPENCODE_GO_API_KEY"
models_url = "https://opencode.ai/inference/go/openai/v1/models"
models = "dynamic"          # dynamic | builtin | explicit
enabled = true

[providers.local]
name = "llama.cpp"
api = "openai-completions"
base_url = "http://127.0.0.1:8080/v1"
auth = "none"
models = "dynamic"
```

- **PROV-01** : un provider DOIT déclarer `api`, `base_url`, `auth` et une source de modèles.
- **PROV-02** : APIs supportées : `openai-completions`, `openai-responses`, `anthropic-messages`, `google-generative-ai`.
- **PROV-03** : `auth` supporte `api_key`, `none`, `command`, `headers`, `oauth` (Must pour OpenAI/ChatGPT et OpenRouter).
- **PROV-04** : `base_url` peut être surchargée par provider/model ; les URLs OpenAI-compatibles sont normalisées. Les APIs `anthropic-messages` et `google-generative-ai` restent disponibles pour un provider custom.
- **PROV-05** : un provider inconnu peut être ajouté par config (endpoint compatible), sans extension.
- **PROV-06** : `harsnake providers list [--json]` expose id, nom, API, auth, état, nombre de modèles.
- **PROV-07** : `harsnake providers add <id>` guide la création (mode non-TUI : questions ligne par ligne ou flags).
- **PROV-08** : `harsnake providers remove <id>` supprime la config et les credentials associés, avec confirmation.
- **PROV-09** : les providers désactivés n'apparaissent pas dans le choix ACP.
- **PROV-10** : les providers built-in de la 1.3 : **OpenAI, OpenRouter, OpenCode Go, DeepSeek, Mistral, local OpenAI-compatible**. Anthropic/Gemini/Copilot ne sont pas built-in ; ils peuvent être ajoutés comme providers custom si nécessaire.

### 4.2 Modes de connexion

- **AUTH-01 — API key stockée** : `harsnake auth login <provider> --mode api-key` ; clé écrite dans `~/.config/harsnake/auth.json` avec permissions `0600`.
- **AUTH-02 — API key environnement** : `auth_env` ou `api_key_env` ; priorité après la clé CLI.
- **AUTH-03 — API key commande** : valeur `!commande` exécutée au moment de la requête, sortie utilisée sans être persistée.
- **AUTH-04 — Local** : aucun header d'auth ; un header custom peut être ajouté par config.
- **AUTH-05 — Headers custom** : `[providers.x.headers]` avec valeurs littérales, `$ENV` ou `!commande`.
- **AUTH-06 — OAuth (Must)** : PKCE loopback + device flow, refresh token, `harsnake auth login <provider> --mode oauth`. Providers ciblés : **OpenAI/ChatGPT** et **OpenRouter**. Le flux DOIT fonctionner avec navigateur local et en mode headless (URL + code à coller).
- **AUTH-07** : précédence : `--api-key` runtime > `auth.json` > `apiKey`/`auth_env` config > variable d'environnement.
- **AUTH-08** : `harsnake auth status [--json]` indique provider, mode, source, expiration OAuth, sans afficher le secret.
- **AUTH-09** : `harsnake auth logout <provider>` supprime le credential stocké et les tokens ; ne touche pas aux variables d'environnement.
- **AUTH-10** : les tokens OAuth sont rafraîchis automatiquement avant expiration ; un refresh échoué produit une erreur actionnable.
- **AUTH-11** : aucun secret dans les logs, transcripts, erreurs ACP ou exports.
- **AUTH-12** : `auth.json` est refusé s'il est lisible par group/other (mode > 0600).
- **AUTH-13** : OAuth stocke `access_token`, `refresh_token`, `expires_at`, `scopes` et `account` (email/label si fourni), sans jamais logger les tokens.
- **AUTH-14** : un callback loopback écoute uniquement `127.0.0.1` sur un port éphémère, avec `state`/PKCE vérifiés ; timeout 5 min.
- **AUTH-15** : OpenAI et OpenRouter utilisent PKCE + loopback ; le device flow reste supporté pour un provider qui l'exige. Aucun provider Copilot built-in en 1.3.
- **AUTH-16** : `harsnake auth login` PEUT ouvrir le navigateur ; en mode headless il affiche l'URL et lit le code saisi.
- **AUTH-17** : un token expiré sans refresh valide place le provider en `reauth_required` ; les modèles restent listés mais indisponibles.

---

## 5. Découverte des modèles

- **MODEL-01** : pour un provider `dynamic`, Harsnake interroge `models_url` (ou l'endpoint standard) et récupère **tous les modèles accessibles au credential**.
- **MODEL-02** : endpoints par API : OpenAI `GET /models`, OpenRouter `/models/user`, OpenCode Go `/models`, DeepSeek `/models`, Mistral `/models`, local/custom `models_url`.
- **MODEL-03** : un modèle découvert expose au minimum `id`, `name`, `context_window`, `max_output_tokens`, `input`, `reasoning`, `thinking`, `cost` (si disponible).
- **MODEL-04** : catalogue built-in versionné pour les métadonnées manquantes et fallback offline.
- **MODEL-05** : cache `~/.cache/harsnake/models.json`, TTL 24 h, rafraîchi par `harsnake models --refresh` et au changement de credential.
- **MODEL-06** : au démarrage, aucun appel réseau n'est requis ; le cache sert de fallback.
- **MODEL-07** : `harsnake models [--provider <id>] [--refresh] [--json]` affiche tous les modèles, groupés par provider.
- **MODEL-08** : identifiant public `provider/model` ; un alias court n'est accepté que s'il est unique.
- **MODEL-09** : `default_model` peut être un `provider/model` ; un `default_provider` + `default_model` est aussi accepté.
- **MODEL-10** : les overrides `models.json`/`[[models]]` remplacent les métadonnées d'un modèle existant, sans dupliquer.
- **MODEL-11** : un provider sans credential valide est listé mais ses modèles sont indisponibles (`auth_required`).
- **MODEL-12** : **aucun plafond arbitraire** de modèles dans Paseo/ACP ; tous les modèles disponibles sont exposés. La liste DOIT rester utilisable pour de grands catalogues (groupement provider, génération incrémentale, budget mémoire).
- **MODEL-13** : `harsnake models --json` inclut `provider`, `id`, `name`, `api`, `context_window`, `max_output_tokens`, `thinking`, `default_thinking`, `available`.
- **MODEL-14** : la fusion built-in + découverte est déterministe : provider découvert > catalogue built-in > overrides utilisateur, avec une seule entrée par `provider/model`.

---

## 6. Thinking réel par modèle

### 6.1 Niveaux

Harsnake adopte les niveaux Pi :

```text
off | minimal | low | medium | high | xhigh | max
```

- **THINK-01** : chaque modèle expose la liste exacte de ses niveaux supportés ; un niveau non supporté est absent de la liste et rejeté par `--thinking`.
- **THINK-02** : `thinkingLevelMap` mappe un niveau vers la valeur/provider ou `null` (niveau masqué) :

```toml
[[models]]
id = "provider/model"
reasoning = true

[models.thinking]
levels = ["off", "minimal", "low", "medium", "high", "xhigh", "max"]
default = "medium"

[models.thinking.provider_values]
minimal = "minimal"
low = "low"
medium = "medium"
high = "high"
xhigh = "xhigh"
max = "max"
```

- **THINK-03** : `off` = pas de paramètre de raisonnement ; **pour un modèle always-thinking, `off` est masqué** et n'est pas proposé.
- **THINK-04** : `minimal` à `high` utilisent la valeur provider par défaut si non mappée ; `xhigh` et `max` sont opt-in et seulement si mappés.
- **THINK-05 — OpenAI Chat Completions** : `reasoning_effort` (ou `reasoning.effort` selon compat) ; niveaux réellement acceptés par le modèle.
- **THINK-06 — OpenAI Responses** : `reasoning.effort` + conservation des reasoning items entre les tours.
- **THINK-07 — Anthropic** : `thinking.type = adaptive` + `output_config.effort` pour les modèles récents, budgets `budget_tokens` pour les modèles compatibles ; `max_tokens` doit rester > budget.
- **THINK-08 — Google Gemini** : `thinkingLevel` ou `thinkingBudget` selon le modèle ; les niveaux non supportés sont masqués.
- **THINK-09 — OpenRouter** : `reasoning.effort` ; `xhigh`/`max` seulement si le modèle les accepte.
- **THINK-10 — locaux/OpenAI-compatibles** : formats `thinking.type`, `enable_thinking`, `chat_template_kwargs`, `thinking_budget` déclarés par `compat` ; pas de champ inventé.
- **THINK-11** : les blocs de raisonnement signés (Anthropic) et les reasoning items (OpenAI Responses) sont conservés dans l'historique interne et rejoués correctement.
- **THINK-12** : le raisonnement est streamé en `agent_thought_chunk` quand le provider l'expose ; sinon le choix est appliqué sans texte de thinking.
- **THINK-13** : le changement de thinking s'applique à la requête LLM suivante ; le tour en cours continue avec l'ancien niveau.
- **THINK-14** : `harsnake models --json` expose `thinking.levels`, `default`, `provider_values` et `visible`.
- **THINK-15** : ACP expose `thought_level` avec les options du modèle courant ; changer de modèle renvoie la liste recalculée.
- **THINK-16** : la compaction utilise `compaction.thinking = "off"` par défaut, surchargeable.
- **THINK-17** : les budgets sont validés : budget < `max_output_tokens` ; les modèles adaptatifs n'utilisent pas de budget fixe.
- **THINK-18** : un modèle sans reasoning expose uniquement `off` (ou aucun `thought_level`) ; un modèle always-thinking n'expose jamais `off`.

---

## 7. Sous-agents

### 7.1 Profils

```toml
[agents.explore]
description = "Explore a codebase without writing"
tools = ["read_file", "glob", "grep"]
model = "provider/fast-model"       # optionnel
thinking = "low"
max_turn_requests = 40
allow_subagents = false

[agents.general]
description = "General implementation worker"
tools = ["read_file", "write_file", "edit_file", "bash", "glob", "grep"]
max_turn_requests = 120
allow_subagents = true
```

Profils built-in : `general`, `explore`, `review`. Les profils projet peuvent les surcharger.

- **SUB-01** : un profil définit description, tools autorisés, modèle/thinking par défaut, budget et `allow_subagents`.
- **SUB-02** : les sous-agents bloquants partagent le `cwd` par défaut ; `explore`/`review` sont read-only ; un sous-agent background qui écrit DOIT utiliser `isolation = "worktree"` par défaut.
- **SUB-03** : un sous-agent ne reçoit **pas** l'historique complet du parent ; il reçoit la tâche, le prompt système, `AGENTS.md`, les skills activées et les fichiers explicitement mentionnés.
- **SUB-04** : les tools MCP et skills sont filtrés par le profil ; un profil read-only ne voit pas `write_file`, `edit_file`, `bash`.
- **SUB-05** : un sous-agent peut utiliser un modèle et un thinking différents du parent.
- **SUB-06** : le résultat contient statut, réponse finale, usage tokens/coût, nombre d'outils, fichiers modifiés et durée.
- **SUB-07** : le résultat injecté dans le parent est limité à 16 Kio ; le reste est résumé/référencé.
- **SUB-08** : plusieurs `spawn_agent` émis dans le même message assistant peuvent s'exécuter en parallèle, max 4.
- **SUB-09** : profondeur maximale 2 (parent → enfant → petit-enfant) ; un enfant `allow_subagents=false` ne peut pas spawn.
- **SUB-10** : maximum 8 sous-agents par tour ; au-delà, erreur d'outil.
- **SUB-11** : l'annulation du parent annule tous les enfants ; l'annulation d'un enfant n'annule pas le parent.
- **SUB-12** : une erreur d'un enfant est un résultat d'outil, pas un crash du parent.
- **SUB-13** : les sous-agents sont auto-approuvés comme le parent.
- **SUB-14** : l'usage et le coût des enfants sont agrégés dans la session parente et dans `usage_update`.
- **SUB-15** : `spawn_agent` est bloquant par défaut ; `background = true` retourne immédiatement un `agentId`.
- **SUB-16** : `spawn_agent` prend `description`, `prompt`, `agent`, `model?`, `thinking?`, `isolation?` (`shared|read_only|worktree`), `background?`, `apply?`, `context_files?`.
- **SUB-17** : un agent enfant ne peut pas modifier le prompt système du parent ni ses tools.
- **SUB-18** : les sous-agents sont visibles comme un `tool_call` ACP `kind: "other"`, titre `Subagent: <nom>`, avec statut et résultat résumé.
- **SUB-19** : si le client ACP annonce `subagents`, Harsnake DEVRAIT exposer les sessions enfants (`subagent_update`, `session_message`) ; sinon le résultat reste un tool result.
- **SUB-20** : un sous-agent bloqué/timeout produit un résultat `failed` avec raison, sans boucle infinie.
- **SUB-26 — background** : un sous-agent background publie son état (`queued|running|completed|failed|cancelled`) via `agent_status` et les événements ACP ; le parent peut continuer ses outils pendant ce temps.
- **SUB-27 — cycle de vie** : outils `agent_status(id)`, `agent_wait(id, timeout_ms)`, `agent_cancel(id)`, `agent_send(id, prompt)`, `agent_apply(id)` et `agent_list()` ; `agent_wait` retourne le résultat final ou `timeout`.
- **SUB-28 — fin de tour parent** : avant de rendre la réponse finale, le parent DOIT attendre les sous-agents actifs (ou les annuler sur `--cancel-children` explicite). Aucun enfant détaché en 1.3.
- **SUB-29 — worktree** : `isolation = "worktree"` crée un worktree git dédié sur une branche `harsnake/subagent-<id>` ; le résultat contient chemin, branche, commit et diffstat. `agent_apply(id)` applique **directement** le diff dans le working tree du parent.
- **SUB-30 — worktree cleanup** : un worktree sans changement est supprimé automatiquement ; après `agent_apply` réussi, le worktree est supprimé par défaut (`cleanup = true`) ; en cas de conflit, il est conservé.
- **SUB-31 — concurrence** : maximum 4 sous-agents actifs par session, background inclus ; les spawns au-delà attendent ou échouent avec un message explicite.
- **SUB-32 — timeouts** : chaque sous-agent a `max_duration` (défaut 15 min) et `max_turn_requests`; à l'expiration il est annulé et retourne `failed`/`timeout`.
- **SUB-33 — notifications** : les transitions background sont émises comme `tool_call_update` ACP et, si disponible, `subagent_update`.
- **SUB-34 — reprise** : les sous-agents ne survivent pas au redémarrage du process ; le statut est perdu et le parent est informé.
- **SUB-35 — isolation des écritures** : deux sous-agents background qui écrivent ne peuvent pas partager le même worktree ; worktree distinct par agent.
- **SUB-36 — agent_apply** : `agent_apply(id, cleanup = true, check_only = false)` :
  - vérifie que l'enfant est `completed` ;
  - calcule le patch entre le commit de base et le HEAD du worktree ;
  - exécute `git apply --check` puis `git apply` dans le workspace parent ;
  - retourne `applied | no_changes | conflict | not_ready` ;
  - ne crée aucun commit ;
  - n'applique jamais partiellement.
- **SUB-37 — conflit** : en cas de conflit ou de working tree parent incompatible, aucun fichier n'est modifié, le worktree est conservé et le résultat contient les fichiers en conflit.
- **SUB-38 — application automatique** : `spawn_agent(..., apply = true)` applique directement le worktree à la fin si l'enfant réussit ; en cas de conflit, le résultat est `apply_conflict` et le worktree reste disponible.
- **SUB-39 — visibilité** : après `agent_apply`, le parent voit les fichiers modifiés dans son `git diff` et peut les réviser avant commit ; `agent_apply` ne commit pas.
- **SUB-40 — sécurité** : `agent_apply` refuse un worktree qui ne correspond pas à un sous-agent de la session, un patch hors workspace, ou un enfant non terminé.

### 7.2 Contexte et sécurité

- **SUB-21** : `context_files` permet au parent de passer des chemins explicitement ; les fichiers sont lus via les outils normaux et soumis au confinement.
- **SUB-22** : le profil `explore` est read-only par défaut.
- **SUB-23** : `isolation = "worktree"` est **Must** en 1.3 ; `shared` et `read_only` restent supportés.
- **SUB-24** : les enfants n'héritent pas des tokens OAuth/API dans leur contexte ; l'accès provider utilise la config/le credential du process.
- **SUB-25** : les enfants ne peuvent pas lire `auth.json` via leurs tools.

---

## 8. Interfaces

### 8.1 CLI

```bash
harsnake providers list
harsnake providers add opencode-go --api openai-completions --auth api-key
harsnake auth login opencode-go --mode api-key
harsnake auth status
harsnake models --provider opencode-go --refresh
harsnake models --json
harsnake agents list
harsnake run "..." --model opencode-go/deepseek-v4.1-flash --thinking xhigh
harsnake run "..." --agent explore "Analyse le dépôt"
harsnake run "..." --cancel-children
```

- **CLI13-01** : `providers`, `auth`, `models`, `agents` sont des commandes non interactives ; l'ajout peut poser des questions ligne par ligne si les flags manquent.
- **CLI13-02** : `--thinking` accepte les 7 niveaux ; erreur listant les niveaux du modèle.
- **CLI13-03** : `--model provider/model` est la forme canonique ; alias unique accepté.
- **CLI13-04** : `run --agent <profil>` lance le prompt avec ce profil (agent racine) ; `--cancel-children` annule les sous-agents actifs à la fin du tour au lieu de les attendre.
- **CLI13-05** : `models --refresh` effectue la découverte réseau ; sans refresh, cache/fallback.
- **CLI13-06** : `agent_status`, `agent_wait`, `agent_cancel`, `agent_send`, `agent_apply` et `agent_list` sont des outils du modèle, pas des commandes CLI.

### 8.2 ACP / Paseo

- **ACP13-01** : `session/new` retourne `configOptions` avec `model` groupé par provider et le modèle par défaut.
- **ACP13-02** : `thought_level` du modèle courant expose uniquement ses niveaux réels.
- **ACP13-03** : `session/set_config_option model` change provider+modèle et renvoie la liste `thought_level` recalculée.
- **ACP13-04** : Paseo peut sélectionner n'importe quel modèle du catalogue ; la sélection est propre à la session.
- **ACP13-05** : les sous-agents sont des tool calls ; les sessions enfants ACP sont optionnelles (capability `subagents`).
- **ACP13-06** : aucun appel réseau au démarrage ACP ; la découverte de modèles est faite au `session/new` ou via cache.
- **ACP13-07** : aucun plafond arbitraire de modèles ; tous les modèles disponibles sont exposés, groupés par provider, et les grands catalogues restent utilisables.

---

## 9. Configuration et migration

- **CONF13-01** : les configs 1.1 restent valides ; `kind = "openai"` est migré en `api = "openai-completions"`.
- **CONF13-02** : `[[models]]` reste un override explicite ; les modèles dynamiques n'ont pas besoin d'être listés.
- **CONF13-03** : `auth.json` séparé de `harsnake.toml`, permissions 0600.
- **CONF13-04** : `harsnake config migrate --to 3` convertit les providers 1.1 et conserve les overrides.
- **CONF13-05** : un provider sans credentials reste configuré mais indisponible ; `auth status` explique pourquoi.

---

## 10. Tests

### 10.1 Providers / modèles

- **TEST13-01** : endpoint `/models` OpenAI mock → tous les modèles listés, pagination.
- **TEST13-02** : OpenRouter `/models/user`, OpenCode Go `/models`, DeepSeek `/models`, Mistral `/models`.
- **TEST13-03** : cache/offline : pas de réseau au démarrage, refresh explicite.
- **TEST13-04** : modèle `provider/model`, alias unique, collision d'alias.
- **TEST13-05** : auth API key env, stockée, commande, priorité.
- **TEST13-06** : OAuth mock OpenAI/OpenRouter (PKCE loopback), refresh, expiration, headless.
- **TEST13-07** : catalogue built-in + découverte provider fusionnés, overrides, aucune entrée dupliquée.

### 10.2 Thinking

- **TEST13-08** : mapping des 7 niveaux pour OpenAI, OpenRouter, OpenCode Go, DeepSeek, Mistral, local.
- **TEST13-09** : niveaux non supportés absents et rejetés ; `off` absent pour always-thinking.
- **TEST13-10** : conservation des signatures/reasoning items sur plusieurs tours.
- **TEST13-11** : ACP `thought_level` recalculé après changement de modèle.
- **TEST13-12** : budgets vs `max_tokens` et erreurs actionnables.

### 10.3 Sous-agents

- **TEST13-13** : `spawn_agent` bloquant avec mock provider ; résultat et usage.
- **TEST13-14** : plusieurs spawns en parallèle, max 4.
- **TEST13-15** : profondeur 2, refus au-delà.
- **TEST13-16** : annulation parent → enfants.
- **TEST13-17** : profil explore read-only, refus des writes.
- **TEST13-18** : résultat tronqué à 16 Kio et résumé.
- **TEST13-19** : erreur enfant → tool result `failed`, parent continue.
- **TEST13-20** : background `agent_status`/`agent_wait`/`agent_cancel`/`agent_send` et attente en fin de tour.
- **TEST13-21** : worktree isolation, branche, diffstat, `agent_apply` direct, `apply = true`, cleanup, conflit sans modification partielle.
- **TEST13-22** : concurrence 4, timeout, mort du process sans orphelin.
- **TEST13-23** : `agent_apply` ne commit pas, refuse un enfant non terminé et un worktree d'une autre session.

### 10.4 Paseo

- **TEST13-24** : Paseo liste tous les modèles du provider (sans plafond) et permet d'en choisir un.
- **TEST13-25** : Paseo affiche les niveaux de thinking réels du modèle sélectionné.
- **TEST13-26** : un sous-agent via `spawn_agent` apparaît comme tool call et termine.
- **TEST13-27** : sessions ACP multiples avec providers/modèles différents.
- **TEST13-28** : grand catalogue (1 000+ modèles) reste utilisable dans l'UI.

---

## 11. Jalons

| Jalon | Contenu | Critère |
|---|---|---|
| M1 — Providers | catalogue built-in + découverte, auth API key/local, OAuth | `models --refresh` + sélection |
| M2 — Thinking | 7 niveaux, mappings provider, ACP | un modèle par API, niveaux corrects |
| M3 — Sous-agents | profils, spawn bloquant/background, worktree, `agent_apply`, limites | tests SUB-01..40 |
| M4 — Paseo | tous les modèles sans plafond, thinking réel, sous-agents | Paseo E2E complet |
| M5 — Release | docs, tests, packaging | v1.3.0 |

---

## 12. Risques

| Risque | Impact | Mitigation |
|---|---|---|
| Providers hétérogènes | thinking incorrect | mapping par modèle, fixtures de requêtes |
| Découverte réseau lente | démarrage lent | cache/offline, refresh explicite |
| OAuth complexe | login cassé | flow mock, fallback API key, device flow headless |
| Sous-agents coûteux | explosion tokens | budgets, profondeur 2, max 8/tour, attente fin de tour |
| Concurrence d'écriture | conflits | read-only par défaut, worktree obligatoire pour background qui écrit, `agent_apply` atomique |
| Grand catalogue Paseo | UI lente | groupement provider, rendu incrémental, tests 1 000+ |
| Secrets | fuite | auth.json 0600, redaction, tests |

---

## 13. Décisions finales

- **OAuth** : Must, providers OpenAI/ChatGPT et OpenRouter.
- **Sous-agents** : bloquants + background, cycle de vie complet (`agent_status`, `agent_wait`, `agent_cancel`, `agent_send`, `agent_apply`, `agent_list`).
- **Worktree** : Must en 1.3 ; `agent_apply` applique **directement** le diff dans le working tree du parent, sans commit, et conserve le worktree en cas de conflit.
- **Catalogue** : built-in + découverte provider, fusionnés.
- **Paseo** : aucun plafond de modèles.

Points à confirmer à l'implémentation :

1. **Providers custom** : Anthropic/Gemini restent-ils supportés uniquement comme endpoints custom, ou faut-il les remettre built-in plus tard ?

---

## 14. Annexes

### A. Modèle de données thinking

```json
{
  "id": "openai/gpt-6.2-sol",
  "reasoning": true,
  "thinking": {
    "levels": ["off", "minimal", "low", "medium", "high", "xhigh", "max"],
    "default": "medium",
    "provider_values": {
      "minimal": "minimal",
      "low": "low",
      "medium": "medium",
      "high": "high",
      "xhigh": "xhigh",
      "max": "max"
    },
    "visible": true,
    "format": "openai_reasoning_effort"
  }
}
```

### B. Outil `spawn_agent`

```json
{
  "description": "Explore the auth module",
  "prompt": "Find where tokens are refreshed and report the call chain.",
  "agent": "explore",
  "model": "opencode-go/deepseek-v4.1-flash",
  "thinking": "low",
  "isolation": "worktree",
  "apply": true,
  "context_files": ["src/auth/mod.rs"]
}
```

### C. Résultat de sous-agent

```json
{
  "status": "completed",
  "agent": "explore",
  "model": "opencode-go/deepseek-v4.1-flash",
  "thinking": "low",
  "text": "The refresh happens in...",
  "usage": { "input": 1200, "output": 800, "total": 2000 },
  "tools": 3,
  "files": [],
  "duration_ms": 4200
}
```

# Agents et commandes

## 1. Agent : définition

Un **agent** est une configuration nommée qui combine :

- un modèle et une requête provider (`model`, `request`) ;
- un prompt système (`system`) et des instructions additionnelles ;
- un mode : `primary`, `subagent` ou `all` ;
- une visibilité (`hidden`) et une couleur ;
- une limite de steps ;
- un ruleset de permissions ;
- un état actif/désactivé.

`Agent.Info` (`packages/schema/src/agent.ts`) est le contrat public. `ConfigAgent.Info` (`packages/schema/src/config/agent.ts`) est la forme de configuration.

## 2. Agents intégrés

`packages/core/src/plugin/agent.ts` déclare les agents de base :

| ID | Nom | Mode | Rôle |
| --- | --- | --- | --- |
| `build` | Build | primary | agent par défaut ; exécute les outils selon les permissions |
| `general` | General | subagent | recherche complexe, tâches multi-étapes, parallélisation |
| `explore` | Explore | subagent | exploration de code en lecture seule, rapide |
| `compaction` | Compaction | primary, hidden | écrit les résumés de contexte |
| `title` | Title | primary, hidden | génère les titres de session |
| `summary` | Summary | primary, hidden | résume une conversation (style PR) |

### `build`

Prompt système par défaut, permissions larges, `question` autorisé. C'est l'agent sélectionné quand aucun autre n'est demandé.

### `general`

- pas de `question` (il ne peut pas bloquer l'utilisateur) ;
- pas de `subagent` (pas de récursion infinie) ;
- hérite des outils de recherche et d'édition selon les permissions globales.

### `explore`

Prompt dédié :

- rôle **exclusivement** recherche/analyse ;
- appels d'outils parallèles ;
- chemins absolus dans la réponse ;
- interdiction de créer/modifier/supprimer/déplacer des fichiers ;
- shell en lecture seule ;
- permissions : tout refuser, puis autoriser `shell`, `grep`, `glob`, `webfetch`, `websearch`, `read`, `external_directory` ;
- `*.env` en `ask`, `*.env.example` autorisé.

C'est le sous-agent utilisé par défaut par la délégation d'exploration.

### `compaction`, `title`, `summary`

Agents **hidden**, non sélectionnables par l'utilisateur :

- `compaction` : écrit le checkpoint de contexte ;
- `title` : prompt de nommage (3–5 mots, sentence case, pas de guillemets) ;
- `summary` : résumé de conversation en 2–3 phrases, style description de PR.

`title` et `summary` refusent tous les outils (`*: deny`).

## 3. Résolution et sélection

`packages/core/src/agent.ts` :

- `defaultID = "build"` ;
- `get(id)`, `resolve(id?)`, `select(session)`, `default()` ;
- un agent inconnu retombe sur `build` ;
- un agent `hidden` n'apparaît pas dans les listes utilisateur ;
- un agent `disabled` est ignoré ;
- la sélection est durable (`session.agent.selected`).

`Agent.Service` est `State.Transformable<Editor>` : les plugins peuvent ajouter/modifier/supprimer des agents à chaud. Un changement publie `agent.updated`.

## 4. Prompt système

`session/system-prompt.ts` compose :

1. identité et rôle de l'agent ;
2. instructions globales/projet (`AGENTS.md`, `CLAUDE.md`) ;
3. skills activées ;
4. description des outils disponibles ;
5. environnement (OS, shell, répertoire, date, fuseau) ;
6. règles de sécurité et de style ;
7. instructions spécifiques à l'agent (`instructions`).

`instructions` peut être :

- une chaîne : introduite comme instructions de l'agent ;
- `{ selected, unselected }` : texte envoyé quand l'agent est sélectionné, puis texte de sortie envoyé une fois lors du changement d'agent.

## 5. Permissions d'agent

Le ruleset de l'agent est fusionné avec la config et la session. Exemple `explore` :

```jsonc
[
  { "action": "*", "resource": "*", "effect": "deny" },
  { "action": "shell", "resource": "*", "effect": "allow" },
  { "action": "grep", "resource": "*", "effect": "allow" },
  { "action": "glob", "resource": "*", "effect": "allow" },
  { "action": "webfetch", "resource": "*", "effect": "allow" },
  { "action": "websearch", "resource": "*", "effect": "allow" },
  { "action": "read", "resource": "*", "effect": "allow" },
  { "action": "read", "resource": "*.env", "effect": "ask" },
  { "action": "read", "resource": "*.env.example", "effect": "allow" },
  { "action": "subagent", "resource": "*", "effect": "deny" },
  { "action": "external_directory", "resource": "*", "effect": "allow" }
]
```

La dernière règle qui matche gagne ; les règles plus spécifiques doivent donc être placées après les génériques.

## 6. Sous-agents

L'outil `subagent` :

- choisit un agent `subagent` ou `all` ;
- crée une session enfant (`parentID`) ;
- transmet le prompt et éventuellement un contexte ;
- attend ou passe en arrière-plan ;
- injecte le résultat dans le parent (message synthétique ou rapport).

Limites :

- profondeur maximale (`subagent-depth.ts`) ;
- un sous-agent `general` ne peut pas créer de sous-agent ;
- `explore` ne peut pas écrire ;
- l'interruption du parent interrompt les enfants (`stop-tree.ts`).

## 7. Commandes slash

`packages/core/src/command.ts` expose `Command.Service` :

- `list()`, `get(name)`, `execute({ name, invocation })` ;
- `Editor.add(definition)` pour les plugins ;
- `State.Transformable` et événement `command.updated`.

Une commande est :

```ts
{
  name, description?,
  execute: (invocation) => Effect<void>
}
```

L'invocation contient `sessionID`, `prompt` (texte, fichiers, agents, skills) et `delivery` (`steer`/`queue`).

### Commandes de configuration

`ConfigCommand.Info` :

| Champ | Rôle |
| --- | --- |
| `template` | prompt de la commande, avec `$ARGUMENTS` |
| `description` | aide |
| `agent` | agent cible |
| `model` | modèle cible |
| `subagent` | exécute dans un sous-agent |
| `subtask` | alias déprécié de `subagent` |

Les commandes sont découvertes dans `.opencode/command/` (fichiers Markdown) et dans la config. Le nom vient du fichier ou de la clé.

### Parsing des arguments

`parseArguments` découpe sur les espaces en conservant :

- les chaînes entre guillemets simples ou doubles ;
- les placeholders `[Image N]`.

`$ARGUMENTS` est remplacé par le texte brut ; `$1`, `$2`… par les arguments positionnels.

### Commandes intégrées

La TUI et l'app ajoutent des commandes d'interface (export, fork, revert, modèle, agent, thème, etc.) via leurs propres registres ; elles ne passent pas toutes par `Command.Service`. Les commandes serveur restent celles de la config et des plugins.

## 8. Rôles dans l'app

L'app web expose des **rôles** (settings `roles`) qui préconfigurent un agent pour une tâche (par exemple revue, documentation). Un rôle est une vue utilisateur ; le contrat sous-jacent reste `Agent.Info`.

## 9. Bonnes pratiques

1. Un agent doit avoir un prompt qui décrit **quand** il est utile, pas seulement ce qu'il fait.
2. Les agents en lecture seule doivent refuser explicitement l'édition.
3. Les sous-agents ne doivent pas pouvoir poser de questions à l'utilisateur.
4. Les commandes doivent être idempotentes ou demander confirmation avant un effet.
5. Ne pas mettre de secret dans un prompt d'agent.
6. Les agents hidden ne doivent pas être sélectionnables par l'UI.

## 10. Fichiers de référence

- `packages/core/src/agent.ts`, `plugin/agent.ts`.
- `packages/core/src/command.ts`, `config/plugin/command.ts`.
- `packages/schema/src/agent.ts`, `command.ts`, `config/agent.ts`, `config/command.ts`.
- `packages/core/src/session/system-prompt.ts`, `instructions.ts`, `subagent-*.ts`.

# 22 — Skills, commandes et extensions

## 1. Skills

### 1.1 Format

Un dossier de skill contient :

```text
.harsnake/skills/<id>/
  SKILL.md
  optional-file.md
```

`SKILL.md` :

```markdown
---
name: docs
description: Search and update the project documentation
autoinvoke: false
---

# Instructions

...
```

- `name` : nom lisible ;
- `description` : une phrase, utilisée dans l'index ;
- `autoinvoke` : si vrai, la skill peut être proposée automatiquement ;
- le corps est chargé uniquement par l'outil `skill`.

### 1.2 Découverte

1. `<cwd>/.harsnake/skills/` ;
2. `~/.config/harsnake/skills/` ;
3. chemins configurés (`skills.paths`) ;
4. skills MCP (phase 2).

Une skill est identifiée par son `id` (nom du dossier) et son nom.

### 1.3 Index

Le prompt contient uniquement :

```text
Skills:
- docs: Search and update the project documentation
- review: Review a diff for bugs
```

Pas le corps.

### 1.4 Activation

- l'outil `skill({ id })` charge le corps ;
- permission `skill` ;
- le contenu est ajouté au contexte du step suivant ;
- taille max 16 Kio ;
- une skill déjà chargée n'est pas rechargée.

### 1.5 Sécurité

- une skill est une instruction, pas une permission ;
- elle ne peut pas élargir les droits ;
- un contenu de skill est traité comme non fiable s'il vient d'un dépôt externe.

## 2. Commandes

### 2.1 Format

```text
.harsnake/commands/review.md
```

```markdown
---
description: Review the current diff
agent: build
model: local/qwen
---
Review the current diff and report bugs.
$ARGUMENTS
```

- `description` : affichée dans ACP ;
- `agent` : agent cible ;
- `model` : modèle cible ;
- `$ARGUMENTS` : arguments bruts ;
- `$1`, `$2` : arguments positionnels.

### 2.2 Découverte

1. `<cwd>/.harsnake/commands/` ;
2. `~/.config/harsnake/commands/` ;
3. config `commands`.

### 2.3 Exécution

Un prompt `/review foo` :

1. résout la commande ;
2. remplace les arguments ;
3. choisit l'agent/modèle ;
4. admet le prompt ;
5. le turn se déroule normalement.

### 2.4 ACP

`available_commands_update` liste les commandes et skills. Un client peut les proposer en autocomplétion.

### 2.5 Commandes intégrées

| Commande | Effet |
| --- | --- |
| `/init` | crée un `AGENTS.md` minimal (phase 2) |
| `/compact` | compaction |
| `/model` | change le modèle (via config option) |
| `/agent` | change l'agent |
| `/clear` | nouvelle session |

MVP : `/compact`, `/model`, `/agent`.

## 3. Sous-agents

### 3.1 Configuration

```jsonc
{
  "agents": {
    "explore": {
      "mode": "subagent",
      "tools": ["read", "glob", "grep"],
      "maxSteps": 20
    },
    "general": {
      "mode": "subagent",
      "tools": ["read", "write", "edit", "glob", "grep", "shell"],
      "maxSteps": 30
    }
  }
}
```

### 3.2 Règles

- un sous-agent ne peut pas poser de question ;
- profondeur max 2 ;
- budget tokens propre ;
- résultat résumé ;
- annulation en cascade.

## 4. Code Mode (extension)

### 4.1 Principe

Un outil `execute` permet au modèle d'écrire un programme qui appelle les outils.

### 4.2 Pourquoi c'est optionnel

- complexité d'exécution ;
- sécurité ;
- tokens de description ;
- les modèles open source écrivent parfois de mauvais scripts.

### 4.3 Design minimal

- runtime Bun isolé ;
- catalogue d'outils exposés ;
- pas de réseau sauf `fetch` autorisé ;
- permissions identiques ;
- snapshots ;
- sortie bornée ;
- timeout.

État implémenté : `codemode.enabled` active le mode full de Core via les flags
`experimental.full_codemode` et `experimental.codemode_repl`. Les scripts disposent
de `path`, `Bun.file`/`Bun.write`/`Bun.Glob`, d'un REPL persistant par session, et des
entrées `timeout`/`background`. Le catalogue reste limité aux outils Harsnake
(`read`, `write`, `edit`, `glob`, `grep`, `shell`, `mcp`). `codemode.agents` active
`agent()`/`llm()` dans les scripts (`experimental.codemode_agents`).

### 4.4 Activation

- config `codemode.enabled` (implémenté) ;
- agent `build` seulement ;
- flag par session.

## 5. Web

### 5.1 `webfetch`

- permission `webfetch` (classe réseau) ;
- HTTPS/HTTP via l'outil Core, taille bornée et timeout ;
- redirections contrôlées, contenu traité comme non fiable ;
- désactivé par défaut.

### 5.2 `websearch`

- provider configuré ;
- permission `network` ;
- résultats bornés ;
- pas de contenu HTML brut.

### 5.3 Activation

`webfetch` : `tools.web.enabled: true` ou `HARSNAKE_WEB=1` (implémenté).
`websearch` : phase 2, désactivé par défaut.

## 6. Images et médias

- `generate_image` / `generate_video` : phase 2 ;
- providers dédiés ;
- stockage blob ;
- permission `task`/`media` ;
- pas dans le prompt initial.

## 7. Questions

- `question` : phase 2 ;
- via `elicitation/form` ACP si disponible ;
- sinon désactivé ;
- un sous-agent ne peut pas questionner.

## 8. Plugins (futur)

- pas de plugin externe au MVP ;
- un plugin doit être un module local, épinglé, audité ;
- hooks minimaux : `tool.before/after`, `session.context`, `provider.request` ;
- pas de sandbox ;
- un plugin peut lire/écrire avec les droits du process ;
- documentation obligatoire.

## 9. Critères d'activation d'une extension

Une extension n'est activée par défaut que si :

1. elle apporte un gain mesurable ;
2. elle ne casse pas le budget tokens ;
3. elle a des tests ;
4. elle a une permission ;
5. elle peut être désactivée par config.

## 10. Critères d'acceptation

1. Une skill n'est pas chargée en entier dans l'index.
2. Une commande résout ses arguments.
3. Un sous-agent ne peut pas questionner.
4. Code Mode est désactivé par défaut.
5. Web est désactivé par défaut.
6. Une extension peut être coupée sans casser le MVP.
7. Les skills/commandes sont listées dans ACP.
8. Les permissions s'appliquent.
9. Les contenus externes sont non fiables.
10. Chaque extension a un budget.

# 09 — Contexte et tokens

## 1. Objectif

À chaque step, Harsnake DOIT savoir où passent les tokens et refuser de dépasser un budget. Le contexte est une ressource construite, pas un historique jeté au modèle.

## 2. Token ledger

Chaque requête produit :

```ts
type TokenLedger = {
  model: string
  estimated: boolean
  sections: {
    system: number
    tools: number
    instructions: number
    skills: number
    mcp: number
    summary: number
    history: number
    toolOutputs: number
    user: number
  }
  input: number
  output: number
  cacheRead: number
  cacheWrite: number
  total: number
  budget: number
}
```

- `estimated: false` si le tokenizer réel est utilisé ;
- `cacheRead` si le provider le renvoie ;
- le ledger est loggé en debug et attaché à la réponse ACP (`_meta["harsnake/usage"]`).

## 3. Budget

### 3.1 Formule

```text
context = model.context
reserveOutput = min(model.output, config.maxOutput)
reserveMargin = max(1024, context * 0.05)
inputBudget = context - reserveOutput - reserveMargin
```

Pour un 32k avec sortie 4k :

```text
inputBudget = 32768 - 4096 - 1638 ≈ 27034
```

### 3.2 Répartition cible

| Section | Part max |
| --- | --- |
| système | 3 % |
| outils | 6 % |
| instructions | 5 % |
| skills | 5 % |
| MCP | 8 % |
| résumé | 10 % |
| historique | 55 % |
| sorties d'outils | 15 % |
| message courant | 5 % |

Les parts sont des plafonds, pas des quotas. Un petit prompt n'utilise pas tout.

### 3.3 Budgets absolus

| Élément | Défaut | Max |
| --- | --- | --- |
| system prompt | 800 tokens | 1 500 |
| définitions d'outils | 1 500 tokens | 3 000 |
| instructions | 1 500 tokens | 4 000 |
| skills index | 500 tokens | 1 500 |
| MCP index | 800 tokens | 2 000 |
| résumé | 2 000 tokens | 4 000 |
| sortie d'outil | 1 500 tokens | 3 000 |
| message utilisateur | 4 000 tokens | 16 000 |
| sortie modèle | 4 000 tokens | modèle |

## 4. Assemblage

### 4.1 Ordre stable

```text
[system]
[tools]
[instructions stables]
[skills index]
[mcp index]
[summary]
[history récent]
[message courant]
```

- Le préfixe `system + tools + instructions` DOIT être stable entre deux steps.
- Le `cwd`, la date et l'heure vont à la fin du système ou dans un message dynamique séparé.
- Les outils sont triés par nom.
- Les instructions sont triées par priorité puis par chemin.

### 4.2 Sections

#### Système

- identité ;
- règles de comportement ;
- style de réponse ;
- sécurité ;
- format des outils.

Pas de listing d'outils : il est dans `tools`.

#### Outils

- nom ;
- description courte ;
- schéma JSON minimal ;
- pas d'exemples sauf nécessaires.

#### Instructions

- `AGENTS.md` du projet ;
- instructions globales ;
- instructions d'agent ;
- taille bornée.

#### Skills

- nom ;
- description ;
- éventuellement `autoinvoke` ;
- **pas** le corps.

#### MCP

- noms de serveurs ;
- outils disponibles (nom + description courte) ;
- **pas** les schémas complets.

#### Résumé

- dernier checkpoint de compaction ;
- sections : objectif, décisions, état, prochaine action, fichiers, contexte.

#### Historique

- messages récents ;
- tool calls et résultats ;
- pas de reasoning non supporté ;
- pas de doublons.

#### Message courant

- texte utilisateur ;
- fichiers attachés ;
- images.

## 5. Sélection de l'historique

### 5.1 Priorité de conservation

1. message courant ;
2. derniers 4 messages ;
3. résultats d'outils récents ;
4. résumé ;
5. messages plus anciens.

### 5.2 Règles de suppression

Quand le budget est dépassé :

1. supprimer les reasoning ;
2. raccourcir les sorties d'outils ;
3. supprimer les tool calls intermédiaires (garder le résultat final) ;
4. supprimer les messages anciens ;
5. compacter ;
6. si insuffisant → `ContextOverflow`.

### 5.3 Messages jamais supprimés

- message courant ;
- résumé ;
- instructions système ;
- dernier résultat d'outil utile.

## 6. Sorties d'outils

### 6.1 Budget

- `read` : 200 lignes / 256 Kio ;
- `grep` : 50 matches ;
- `shell` : 8 000 caractères ;
- `glob` : 500 chemins ;
- `task` : 2 000 caractères ;
- `mcp` : 6 000 caractères.

### 6.2 Stockage

- contenu complet dans `<data>/tool-output/<id>` ;
- le modèle reçoit un extrait + le chemin ;
- `read` peut relire le fichier ;
- rétention 7 jours / 1 Gio.

### 6.3 Déduplication

- si le même fichier est lu deux fois sans changement, renvoyer une référence ;
- si un diff est déjà dans le contexte, ne pas renvoyer le fichier complet ;
- si un résultat d'outil est identique, renvoyer `same as <callID>`.

## 7. Compaction

### 7.1 Seuil

```text
trigger = inputBudget * 0.72
hard    = inputBudget * 0.85
```

- à `trigger`, compaction au prochain point sûr ;
- à `hard`, compaction immédiate avant le step.

### 7.2 Queue conservée

- `keep.tokens` par défaut : `inputBudget * 0.15` ;
- au moins 4 messages ;
- au plus 20 messages.

### 7.3 Résumé

Format :

```markdown
## Objective
...
## Decisions
...
## Work State
...
## Next Move
...
## Relevant Files
...
## Important Context
...
```

Règles :

- pas de narration ;
- pas de répétition des instructions ;
- chemins exacts ;
- état Git (modifié/commit/push) ;
- questions non résolues ;
- max 2 000 tokens.

### 7.4 Coût

- la compaction utilise un modèle dédié (`compaction.model`) ;
- par défaut, le même modèle mais avec `maxOutput` bas ;
- pas de précompaction en arrière-plan au MVP (coût inutile) ;
- un résumé jamais utilisé ne doit pas être généré.

## 8. MCP

### 8.1 Problème

Un serveur MCP peut exposer 50 outils avec des schémas volumineux. Les injecter tous coûte 5–15k tokens.

### 8.2 Solution

- index : `nom + description courte` ;
- outil `mcp` avec `list`/`describe`/`call` ;
- allowlist par session ;
- `describe` charge le schéma à la demande ;
- `call` exécute.

### 8.3 Limites

- max 20 serveurs par session ;
- max 100 outils listés ;
- description tronquée à 200 caractères ;
- schéma max 4 Kio.

## 9. Skills

- index : `id + name + description` ;
- corps chargé par l'outil `skill` ;
- fichiers annexes non chargés ;
- une skill déjà chargée n'est pas rechargée ;
- max 16 Kio de corps.

## 10. Cache

### 10.1 Prefix caching

- préfixe stable ;
- pas de date/heure dans le préfixe ;
- pas de `cwd` dans le préfixe ;
- pas de random ;
- ordre des outils stable ;
- version du prompt dans un champ séparé.

### 10.2 Mesure

- `cacheRead` / `cacheWrite` ;
- taux de cache par session ;
- si < 30 %, logguer un avertissement ;
- ne pas casser le cache pour économiser 10 tokens.

## 11. Images et PDF

- attachés seulement si le modèle les supporte ;
- max 10 Mio par fichier ;
- downscale à 2048 px si possible ;
- ne pas joindre une image déjà présente dans l'historique ;
- PDF : max 20 pages ;
- sinon : chemin + métadonnées.

## 12. Prompt système

- max 800 tokens ;
- pas de listing exhaustif des outils ;
- pas de règles redondantes ;
- pas de date/heure dans le préfixe ;
- versionné (`promptVersion`).

## 13. Modèles open source

- budgets plus stricts (32k) ;
- moins d'outils ;
- descriptions plus courtes ;
- pas de reasoning inutile ;
- sorties plus courtes ;
- température basse pour les outils ;
- tokenizer réel.

## 14. Mesure et tests

### 14.1 Logs

```json
{
  "event": "token.ledger",
  "sessionID": "ses_...",
  "step": 3,
  "model": "qwen-coder",
  "sections": { "system": 620, "tools": 1100, "history": 12000, "toolOutputs": 2400 },
  "input": 18000,
  "output": 1200,
  "cacheRead": 9000,
  "budget": 27000
}
```

### 14.2 Tests

- un prompt de 100k caractères est refusé ou compacté ;
- une sortie de 1 Mo ne dépasse pas le budget ;
- 50 outils MCP n'ajoutent pas 10k tokens ;
- le cache hit est mesuré ;
- le ledger est cohérent avec l'usage provider (±15 %).

## 15. Critères d'acceptation

1. Aucun step ne dépasse `inputBudget`.
2. Le système tient en < 800 tokens.
3. Les outils MVP tiennent en < 1 500 tokens.
4. Une sortie d'outil > budget est stockée.
5. Une compaction se déclenche à 72 %.
6. Le résumé fait < 2 000 tokens.
7. Les skills ne sont pas chargées en entier.
8. Les MCP ne sont pas tous injectés.
9. Le cache hit est mesuré.
10. Le ledger est visible en debug.

# Code Mode

## 1. Principe

Code Mode permet au modèle d'écrire et d'exécuter un **programme** (JavaScript/TypeScript via Bun) au lieu d'enchaîner des appels d'outils un par un. Le programme peut :

- appeler les outils exposés ;
- lire/écrire des fichiers ;
- lancer des commandes ;
- faire des requêtes HTTP ;
- produire des artefacts et des médias ;
- retourner un résultat structuré.

L'outil modèle est `execute` (`packages/core/src/codemode/tool.ts`). Il n'y a **pas** de groupe HTTP dédié : l'exposition passe par l'outil et les jobs.

## 2. Pourquoi

- Réduire le nombre d'allers-retours modèle → outil.
- Permettre des boucles, du filtrage et de l'agrégation en code.
- Garder les gros résultats hors du contexte (seul le résultat final est renvoyé).
- Rendre les scripts **durables** : un job peut survivre à un crash et reprendre.

## 3. Architecture

| Fichier | Rôle |
| --- | --- |
| `codemode/tool.ts` | outil `execute`, schémas, phases durables |
| `codemode/repl.ts` | sessions REPL chaudes, exécution |
| `codemode/job.ts` | job durable, reprise |
| `codemode/job-run.ts` | exécution d'un job |
| `codemode/catalog.ts` | catalogue d'outils exposé au script |
| `codemode/agents.ts` | accès aux sous-agents |
| `codemode/api.ts` | URLs `opencode://` |
| `codemode/fetch.ts` | `fetch` contrôlé |
| `codemode/bun.ts` | primitives Bun |
| `codemode/snapshots.ts` | snapshots de fichiers |
| `codemode/diffs.ts` | diffs produits par le script |
| `codemode/path.ts` | résolution de chemins |
| `codemode/input-blocks.ts` | blocs d'entrée |
| `codemode/sql.ts` | tables REPL |
| `codemode/handoff-signal.ts` | handoff vers un agent |

## 4. Sessions REPL

`repl.ts` maintient des sessions chaudes :

- `MAX_WARM_SESSIONS = 64` ;
- `MAX_WARM_BYTES = 256 Mio` ;
- `IDLE_TTL_MS = 30 min` ;
- `SUBAGENT_IDLE_TTL_MS = 5 min`.

Une session REPL conserve l'état entre exécutions (variables, imports) tant qu'elle est chaude. Au-delà des limites, les sessions les moins récemment utilisées sont évincées.

Le script s'exécute dans un runtime Bun isolé par session, avec un accès contrôlé aux outils et au système.

## 5. Outil `execute`

Entrée :

- `program` : le code à exécuter ;
- éventuellement `files`, `timeout`, `description`.

Sortie :

```ts
{
  output: string,
  toolCalls: Array<{ tool, status, input?, metadata? }>,
  error?: true,
  files: Array<{ data, mime, name? }>
}
```

- `output` est le résultat modèle ;
- `toolCalls` trace les appels effectués (pour l'UI et la projection) ;
- `files` contient les fichiers produits (images, PDF…), attachés même si le programme ne les retourne pas ;
- `error` indique un échec contrôlé.

### Phases durables

Un outil peut déclarer `durable` :

- `start` : démarre le travail et retourne des données JSON ;
- `wait` : attend la fin ;
- `cancel` : annule.

Le registre applique les mêmes input, permissions et hooks qu'un appel direct. Un script interrompu peut reprendre ses appels durables sans les rejouer.

## 6. Catalogue

`catalog.ts` construit la vue des outils disponibles :

- noms et schémas ;
- descriptions adaptées au mode Code Mode ;
- namespaces ;
- outils filtrés par policy et par agent ;
- outils durables vs immédiats.

Le modèle voit ce catalogue dans la description de `execute` et dans le prompt système.

## 7. API `opencode://`

`api.ts` permet à un script d'appeler l'API HTTP locale :

```ts
await fetch("opencode:///api/session/current")
```

- seules les URLs `opencode:///api/...` sont acceptées ;
- `/api/session/current` est remplacé par la session appelante ;
- le flag `opencode_api` doit être actif ;
- le service est remplacé par le serveur réel (`CodeModeApi.configured`) ;
- pas de host : `opencode://<host>/` est réservé à un futur accès multi-serveur.

## 8. Accès fichiers et shell

- `path.ts` résout les chemins dans la Location et applique `external_directory`.
- `snapshots.ts` capture l'état avant/après pour les diffs.
- `diffs.ts` produit les diffs des fichiers modifiés par le script.
- `fetch.ts` applique les règles réseau et les permissions.
- `bun.ts` expose des primitives contrôlées (lecture, écriture, spawn) plutôt que Bun brut.
- Le shell en Code Mode n'a ni timeout ni background : la commande va jusqu'au bout (mais reste annulable).

## 9. Jobs et reprise

`job.ts` crée un job `codemode` :

- état durable dans `job` ;
- reprise après crash ;
- annulation via `cancel` ;
- progression et résultat ;
- handoff éventuel vers un sous-agent.

Les tables `codemode_repl_session`, `codemode_repl_blob`, `codemode_repl_blob_ref` conservent les sessions et les blobs produits.

## 10. Snapshots et diffs

Avant un script qui peut écrire, un snapshot est capturé. Après exécution :

- les fichiers modifiés sont comparés ;
- les diffs sont attachés au résultat ;
- l'UI peut afficher les changements ;
- un revert peut les annuler.

## 11. Handoff

Un script peut demander un **handoff** :

- vers un sous-agent pour une tâche longue ;
- vers un autre agent/modèle ;
- avec un contexte préparé.

`ServerHandoff` porte le signal ; le runner reprend avec la nouvelle cible sans terminer la session.

## 12. Sécurité

1. Le script s'exécute avec les permissions de la session : pas de privilege escalation.
2. Les accès hors Location exigent `external_directory`.
3. `opencode://` est limité à `/api/` et à la session courante.
4. Les secrets ne doivent pas être lisibles par le script ; utiliser `request_secret`.
5. Un script peut lancer un shell : la permission `shell` s'applique.
6. Les résultats volumineux sont tronqués ou stockés hors contexte.
7. Un job Code Mode interrompu ne doit pas rejouer un effet non idempotent.

## 13. Configuration et flags

- `full_codemode` : active la surface complète (aplatissement des scripts dans la timeline).
- `opencode_api` : autorise `opencode://`.
- `experimental.codemode` : selon le canal.
- Le mode Code Mode est aussi exposé par l'app via `scriptDiffs` et les réglages de timeline.

## 14. Fichiers de référence

- `packages/core/src/codemode/` (tous les fichiers listés ci-dessus).
- `packages/core/src/tool.ts` : intégration au registre.
- `packages/schema/src/job.ts`, `tool.ts`.
- `specs/v2/tools.md`.
- `packages/session-ui/src/timeline/` : rendu des scripts.

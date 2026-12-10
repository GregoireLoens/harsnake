# Session : modèle, façade et cycle de vie

## 1. Définition

Une **Session** est l'unité de conversation durable. Elle porte :

- une identité (`ses_...`), un slug, une version ;
- une **Location** (répertoire, workspace optionnel) et un sous-chemin ;
- un projet parent, éventuellement une session parente (sous-agent) et une origine de fork ;
- un agent, un modèle, des permissions ;
- un historique de messages et de parties ;
- une **inbox** durable de travail admis mais pas encore visible ;
- un état d'exécution (busy/idle, compaction, claim de reprise) ;
- des compteurs d'usage et un revert éventuel.

Le code distingue la **façade publique** `Session` (`packages/core/src/session.ts`) de l'**implémentation** (`session/session.ts`, `store.ts`, `execution.ts`, `runner/`). La façade expose des opérations stables ; l'implémentation gère admission, projections, runners et reprise.

## 2. Façade `Session.Service`

### Lecture

| Méthode | Rôle |
| --- | --- |
| `list(filter, limit, cursor)` | liste paginée par curseur ; le curseur fige les filtres |
| `get(id)` | métadonnées |
| `messages(input)` | messages projetés, avec pagination |
| `message({ sessionID, messageID })` | un message |
| `context(sessionID)` | contexte envoyé au modèle (messages système inclus) |
| `inbox(sessionID)` | travail admis non encore projeté |
| `log({ sessionID, after, follow })` | journal durable rejouable |
| `diff({ from, to, context })` | diffs des fichiers modifiés par un tour ou une plage |
| `cwd(sessionID)` | répertoire de travail expérimental |

Variantes expérimentales `messagesWithRefs`/`messageWithRefs`/`inboxWithRefs` : les médias restent des références `media:<hash>` au lieu d'être matérialisés, quand `experimental.media_blob` est actif.

### Écriture

| Méthode | Rôle |
| --- | --- |
| `create(input)` | crée la session (projet, Location, agent/modèle par défaut) |
| `fork(input)` | duplique jusqu'à un point de fork |
| `remove(id)` | supprime la session et ses dépendances |
| `prompt(input, onAccepted)` | admet un prompt et réveille l'exécution |
| `command(...)` | exécute une commande slash comme entrée |
| `shell(...)` | lance une commande shell liée à la session |
| `skill(...)` | active une skill |
| `synthetic(...)` | injecte un message système |
| `compact(...)` | demande une compaction |
| `generate(...)` | génère du texte sans muter l'historique |
| `switchAgent`, `switchModel` | changent le contexte |
| `rename`, `archive`, `unarchive`, `setMetadata`, `setPermissions` | métadonnées |
| `move(...)` | change de Location |
| `cancelInbox`, `steerInbox`, `queueInbox` | pilotent la file |
| `revert.stage/clear/commit` | annulation durable |
| `resume`, `interrupt`, `wait`, `background` | exécution |
| `view({ idle })` | marque la session comme vue |

### Lecture du journal

`log` renvoie un `Stream` d'événements durables et de marqueurs `Synced`. Le watermark du marqueur peut dépasser le dernier événement émis, car d'autres agrégats partagent l'espace de séquence.

## 3. Création

`Session.create` :

1. résout le projet et la Location (`projectID`, `directory`, `workspaceID`) ;
2. choisit l'agent par défaut (`default_agent` ou `build`) et le modèle par défaut ;
3. génère l'ID (`ses_` + `descending()`), le slug et la version ;
4. publie `session.created` (durable) ;
5. projette la ligne `session_v2` ;
6. enregistre la session dans la table de routage du bus ;
7. retourne `Session.Info`.

Une session de sous-agent est créée avec `parentID`, et éventuellement une profondeur limitée. Une session forkée porte `fork_session_id` et `fork_boundary`.

## 4. Admission d'un prompt

L'admission est **durable avant d'être visible**. `Session.prompt` :

1. valide les fichiers, agents, skills et mentions ;
2. applique la politique de permissions (lecture des fichiers attachés, agents autorisés) ;
3. prépare un `SessionInbox.Info` (`type: "user"`, payload, `delivery`) ;
4. publie `session.inbox.enqueued` dans une transaction qui écrit la ligne `session_inbox` ;
5. réveille `SessionExecution` (`wake`) ;
6. éventuellement, exécute `onAccepted` (étape de durabilité bornée) ;
7. retourne un handle permettant d'attendre la fin ou d'observer les événements.

`delivery` vaut :

- `"steer"` (défaut) : l'élément est livré au prochain point d'insertion, peut orienter le step en cours ;
- `"queue"` : il attend la fin du turn courant.

Un prompt annulé avant livraison devient `session.inbox.cancelled` ; un prompt livré devient un message utilisateur via `session.inbox.delivered`.

### Pourquoi une inbox

- Un prompt accepté ne doit pas être perdu si le serveur tombe avant le premier token.
- Le drain doit pouvoir sérialiser les entrées et choisir leur point d'insertion (avant/après un step, à la fin d'un turn).
- Les sous-agents et les résultats de jobs doivent pouvoir injecter des messages synthétiques sans concurrence.

## 5. Messages et parties

`session_message` stocke le message avec un `seq` par session. `session_part` stocke les parties ordonnées :

- `text`, `reasoning` ;
- `tool` (input, état, résultat, erreur) ;
- `file`, `snapshot`, `patch` ;
- parties de compaction et de revert.

Les types de message incluent `user`, `assistant`, `system`, `synthetic`, `skill`, `shell`, `compaction`, `idle`, `agent-switched`, `model-switched`, `location-switched`.

Les messages assistants portent le modèle, l'agent, l'usage, le retry et la raison de fin. Les parties sont écrites en streaming puis closes ; une partie non terminale est réparée au démarrage (`settleStaleToolCalls`, `settleStaleCompactions`).

## 6. Shell

`Session.shell` :

- sélectionne le shell (`ShellSelect`, config `shell`, shell de l'environnement) ;
- crée un job de type `shell` ;
- attache la commande à la session comme message `shell` ;
- streame la sortie, le code de sortie et la durée ;
- publie `session.shell.started`/`session.shell.ended` ;
- peut être interrompu ou passé en arrière-plan.

Le shell s'exécute dans l'**Environment** résolu (local, machine distante, workspace), pas nécessairement sur l'hôte du serveur.

## 7. Skills

`Session.skill` active une skill :

1. résout la skill (`skill://`, dossier `SKILL.md`, skill MCP) ;
2. vérifie la policy `skill.use` ;
3. publie `session.skill.activated` ;
4. ajoute le contenu et les fichiers au contexte du prochain step ;
5. peut demander une approbation (`skill` permission) selon les règles.

## 8. Compaction

`Session.compact` admet un élément d'inbox de type `compaction` (barrière), avec `delivery` `steer` ou `queue`. Le runner exécute la compaction au point d'insertion :

- résumé des messages anciens ;
- réécriture de l'historique ;
- conservation des messages récents et des instructions ;
- publication `session.compaction.*`.

Voir `03-core/03-compaction.md`.

## 9. Revert

Le revert est **durable et en trois phases** :

1. `stage({ messageID, files? })` : capture les fichiers concernés (snapshot) et l'état de conversation ; publie `session.revert.staged` ;
2. `clear(sessionID)` : annule le revert préparé ;
3. `commit(sessionID)` : restaure les fichiers et tronque l'historique ; publie `session.revert.committed`.

Un revert ne peut pas être préparé pendant qu'une exécution est active (`BusyError`). Il est utilisé par l'UI pour « undo » et par les outils pour annuler une édition.

## 10. Fork, move et transfert

- **Fork** : copie les messages jusqu'à un point, crée une nouvelle session avec `fork_session_id`, `fork_boundary`, et publie `session.forked`. Le fork ne copie pas les jobs en cours.
- **Move** : change la Location d'une session (`session.moved`) ; le bus route les événements vers l'ancienne et la nouvelle Location pendant la transition.
- **Transfer** (`session/transfer.ts`) : exporte/importe une session entre serveurs (JSON), avec messages, parties et métadonnées ; les identifiants peuvent être conservés ou régénérés selon le mode.
- **Search** (`session/search.ts`, `search-build.ts`, `search-index.ts`) : index de recherche de sessions, construit au démarrage et maintenu par les événements.

## 11. Sous-agents

Un sous-agent est une session enfant créée par l'outil `subagent` :

- `parentID` renseigné, profondeur limitée (`subagent-depth.ts`) ;
- job de type `subagent` (`subagent-job.ts`) ;
- résultat injecté dans le parent via `session.synthetic` ou un message de rapport (`subagent-completion.ts`, `background-result.ts`) ;
- reprise : le job parent possède la reprise des enfants (`stop-tree.ts` pour l'interruption en cascade).

Le sous-agent a son propre modèle, agent et permissions, hérités ou surchargés.

## 12. Titre, usage, stats

- **Titre** : généré à partir du premier prompt, en arrière-plan, sans retarder le modèle (`session/title.ts`).
- **Usage** : chaque step enregistre tokens et coût (`session/usage.ts`) ; les agrégats sont projetés dans `session_v2` (`tokens_*`, `cost`).
- **Stats** : `session/stats.ts` calcule les compteurs exposés par l'API (messages, outils, tokens, coûts, durées).
- **Contexte** : `context-usage.ts` et `context-usage-classify.ts` estiment la fenêtre utilisée et classifient les grosses contributions (outils, fichiers, instructions).

## 13. États et invariants

Une session est :

- **idle** : aucune exécution locale, pas de claim ;
- **busy** : exécution active ou claim non terminal ;
- **compacting** : compaction en cours ;
- **archived** : masquée des listes par défaut ;
- **reverted** : un revert est préparé ou appliqué.

Invariants :

1. Un seul drain par session à la fois (coordinateur process-local + claim durable).
2. Un prompt accepté est durable avant d'être visible.
3. Un message projeté a un `seq` strictement croissant.
4. Une partie non terminale est réparée au démarrage.
5. Un revert ne s'applique jamais à une session busy.
6. La suppression est en cascade et purge le routage du bus.

## 14. Fichiers de référence

- `packages/core/src/session.ts` : façade.
- `packages/core/src/session/session.ts` : création, admission, shell, skill, compaction, revert.
- `packages/core/src/session/store.ts` : projections, pagination, claim, messages.
- `packages/core/src/session/inbox.ts` : file durable et livraison.
- `packages/core/src/session/projector.ts` : projecteurs d'événements.
- `packages/core/src/session/history.ts`, `context.ts`, `system-prompt.ts` : composition du contexte.
- `packages/core/src/session/search*.ts` : index de recherche.
- `packages/core/src/session/transfer.ts` : export/import.
- `packages/core/src/session/subagent-*.ts`, `stop-tree.ts` : sous-agents.

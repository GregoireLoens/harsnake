# Événements de session

## 1. Pourquoi un journal

Une session OpenCode est **durable** : elle survit à un crash, à un redémarrage du serveur et au changement de client. Le journal d'événements est la source de vérité ; les tables `session_*`, `session_message`, `session_part` et `session_inbox` sont des **projections**. Un client qui se reconnecte peut rejouer le journal depuis son dernier curseur et retrouver un état exact, sans recharger toute la conversation.

Deux niveaux coexistent :

- les **événements durables** (`session.*`) : persistés, ordonnés par `seq` dans l'agrégat de session, rejouables ;
- les **événements de streaming** (`session.text.delta`, `session.tool.progress`…) : durables ou éphémères selon le type, mais toujours porteurs d'un identifiant de message/partie pour la projection.

## 2. Enveloppe

```ts
type SessionEvent = {
  id: Event.ID            // evt_...
  type: string
  created: number         // millisecondes
  location?: { directory, workspaceID? }
  durable?: { aggregateID: SessionID, seq: number, version: number }
  data: unknown
}
```

`seq` est **par session**. Deux sessions n'ont pas d'ordre relatif garanti.

## 3. Cycle de vie d'une session

### Création et identité

| Événement | Charge utile | Projection |
| --- | --- | --- |
| `session.created` | id, slug, version, projectID, location, subpath, title, agent?, model? | ligne `session_v2` |
| `session.agent.selected` | sessionID, agent | colonne agent |
| `session.model.selected` | sessionID, model | colonne modèle |
| `session.moved` | sessionID, de/vers Location | routage du bus, colonne location |
| `session.renamed` | sessionID, title | titre |
| `session.metadata.updated` | patch | colonne metadata |
| `session.permissions` | ruleset | permissions de session |
| `session.viewed` | sessionID, timestamp | `time.viewed` |
| `session.archived` / `session.unarchived` | sessionID | `time.archived` |
| `session.forked` | parent, enfant, point de fork | nouvelle session + copie des messages |
| `session.deleted` | sessionID | suppression en cascade, purge du bus |

### Conversation

| Événement | Rôle |
| --- | --- |
| `session.inbox.enqueued` | un prompt/une commande entre dans la file durable |
| `session.inbox.delivered` | l'élément est consommé et devient un message visible |
| `session.inbox.cancelled` | l'élément est annulé avant livraison |
| `session.inbox.delivery.changed` | la politique de livraison change (immédiat, à la fin du step, etc.) |
| `session.message.content.updated` | édition du contenu d'un message utilisateur |
| `session.synthetic` | message injecté par le système (résultat de shell, de sous-agent, notification) |
| `session.skill.activated` | activation d'une skill |
| `session.instructions.updated` | instructions ambiantes recomposées |
| `session.usage.recorded` | tokens/coût d'un appel |
| `session.usage.updated` | agrégat d'usage |

## 4. Exécution

Le cycle d'exécution est le cœur de la reprise après crash.

| Événement | Signification |
| --- | --- |
| `session.execution.started` | un drain commence ; un **claim** write-ahead est écrit dans la même transaction |
| `session.execution.succeeded` | terminal normal, claim libéré |
| `session.execution.failed` | terminal en erreur, claim libéré |
| `session.execution.interrupted` | terminal interrompu ; la raison distingue `user` de `shutdown` |
| `session.step.started` | un step (un appel modèle) commence |
| `session.step.first-token` | premier token reçu (métrique de latence) |
| `session.step.streamed` | le flux a produit des deltas |
| `session.step.ended` | step terminé (raison, usage) |
| `session.step.failed` | step en erreur |
| `session.retry.scheduled` | un retry est planifié (backoff, raison) |

Un **Step** = un `llm.stream`. Un tour produit peut contenir plusieurs steps (appels d'outils, retries, compaction).

### Claim et reprise

1. Au début d'un drain, `SessionExecution` publie `session.execution.started` **et** écrit un claim (`owner`, `job`, `started`) dans la même transaction.
2. Un terminal normal libère le claim.
3. Une interruption `shutdown` **conserve** le claim et la ligne de job.
4. Au démarrage, `SessionRestart` cherche les claims sans terminal et reprend les sessions concernées.
5. Les sous-agents ont leur propre chemin : le job parent possède la reprise des enfants.

Le claim est un **marqueur de récupération**, pas un verrou distribué : il ne garantit ni exactly-once ni fencing multi-serveurs. Un seul serveur possède une base donnée.

## 5. Streaming

| Événement | Projection |
| --- | --- |
| `session.text.started` | crée une partie texte |
| `session.text.delta` | ajoute au texte |
| `session.text.ended` | clôt la partie |
| `session.reasoning.started` | crée une partie raisonnement |
| `session.reasoning.delta` | ajoute |
| `session.reasoning.ended` | clôt |
| `session.tool.input.started` | début de l'accumulation des arguments |
| `session.tool.input.delta` | fragment d'arguments |
| `session.tool.input.ended` | arguments complets |
| `session.tool.called` | l'outil est appelé (nom, callID) |
| `session.tool.durable` | l'outil devient durable (job long) |
| `session.tool.progress` | progression |
| `session.tool.success` | résultat |
| `session.tool.failed` | erreur |

Les parties sont stockées dans `session_part` avec un statut (`streaming`, `running`, `completed`, `error`) et un ordre stable.

## 6. Compaction et revert

| Événement | Rôle |
| --- | --- |
| `session.compaction.started` | début de compaction |
| `session.compaction.delta` | résumé en cours |
| `session.compaction.ended` | historique réécrit |
| `session.compaction.failed` | échec, historique conservé |
| `session.revert.staged` | un revert est préparé (fichiers sauvegardés) |
| `session.revert.committed` | revert appliqué |
| `session.revert.cleared` | revert annulé |

Le revert est **durable** : les fichiers nécessaires sont capturés avant l'action, puis restaurés au commit.

## 7. Shell et jobs

| Événement | Rôle |
| --- | --- |
| `session.shell.started` | commande shell associée à la session |
| `session.shell.ended` | sortie, code, durée |

Les jobs longs (subagent, image, vidéo, Code Mode) vivent dans la table `job` et publient leurs propres événements ; la session voit surtout les transitions de step et les messages synthétiques de résultat.

## 8. Inbox : machine à états

```text
enqueue ──► session_inbox (pending)
                │
                ├── cancelled  (session.inbox.cancelled)
                └── delivered  (session.inbox.delivered)
```

- L'inbox est **durable** : un prompt accepté n'est pas perdu si le serveur tombe avant le premier token.
- La livraison peut être immédiate ou différée à la fin du step courant (`delivery.changed`).
- Le drain est sérialisé par session : un seul `SessionExecution` à la fois.
- Un prompt en cours d'exécution peut être interrompu ; l'élément repasse ou reste `delivered` selon l'état.

## 9. Versionnement

Chaque définition durable porte une `version`. `SessionLegacy.event(type, data)` met à niveau les anciennes formes au décodage :

- champs renommés ;
- structures plates devenues imbriquées ;
- anciens types de messages ;
- anciens identifiants.

Une version inconnue est une erreur de décodage, pas une corruption silencieuse. Les événements persistés restent lisibles par les versions suivantes tant que `SessionLegacy` couvre leur version.

## 10. Événements éphémères

Tous les événements de session ne sont pas durables. Sont éphémères notamment :

- `session.status` (état agrégé pour l'UI) ;
- `session.idle` ;
- `session.error` (notification) ;
- `session.updated` (rafraîchissement) ;
- certains événements de progression.

Ils ne sont pas rejoués : un client qui se reconnecte reconstruit l'état depuis les projections, pas depuis ces signaux.

## 11. Journal d'une session

```http
GET /api/session/:sessionID/log?after=<seq>&follow=true
```

- `after` est **exclusif** ;
- `follow: false` termine à la fin du journal ;
- `follow: true` rejoue puis bascule en direct ;
- un marqueur `log.synced` indique le watermark atteint.

Le client peut donc :

1. charger l'état courant par les endpoints de lecture ;
2. s'abonner au journal avec le dernier `seq` connu ;
3. recevoir les événements manquants, puis le direct ;
4. utiliser `log.synced` pour savoir quand le replay est terminé.

## 12. Invariants

1. **Un fait, un événement** : ne pas dupliquer un état dérivable.
2. **Projection dans la transaction** : jamais d'écriture après le commit.
3. **Séquence par agrégat** : pas d'ordre global supposé.
4. **Replay idempotent** : un événement rejoué est identique ou échoue explicitement.
5. **Le journal décrit le passé**, il ne transporte pas de commandes.
6. **Les deltas ne sont pas l'état** : la projection matérialise l'état ; un client ne doit pas reconstruire un message uniquement à partir des deltas sans gérer les trous.

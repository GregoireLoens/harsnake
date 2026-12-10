# Événements, bus et durabilité

## 1. Deux familles d'événements

`packages/schema/src/event.ts` définit le concept d'événement et deux constructeurs :

```ts
Event.durable({ type, aggregate, version, schema })
Event.ephemeral({ type, schema })
```

| Famille | Persisté | Numéro de séquence | Rejouable | Exemples |
| --- | --- | --- | --- | --- |
| **Durable** | Oui (si `persist`) | Oui, par agrégat | Oui | `session.created`, `session.inbox.enqueued`, `session.execution.started`, `session.tool.success` |
| **Éphémère** | Non | Non | Non | `server.connected`, `global.disposed`, `location.shutdown`, `config.updated` |

Un événement durable déclare un **agrégat** (`aggregate`) : le champ du payload qui identifie le flux ordonné. Pour les sessions, c'est `sessionID` ; pour les worktrees, `worktreeID`.

Le manifeste `packages/schema/src/durable-event-manifest.ts` agrège les définitions durables connues :

```ts
export const Durable = Event.durableMap([
  ...SessionEvent.DurableDefinitions,
  Worktree.Event.Resolved,
])
```

## 2. Enveloppe d'un événement

```ts
{
  id: evt_...
  type: "session.tool.success"
  created: 1765...
  location?: { directory, workspaceID }
  metadata?: { ... }
  durable?: {
    aggregateID: "session-id"
    seq: 42
    version: 3
  }
  data: { ... }
}
```

- `id` est un identifiant ULID-like (`evt_`), généré par `Event.ID.create()`.
- `location` est ajoutée automatiquement quand un service `Location` est présent, sauf `global: true`.
- `seq` est **par agrégat**, pas global. Deux sessions peuvent avoir des séquences indépendantes.
- `version` permet de faire évoluer le schéma d'un événement durable ; les anciennes données sont mises à niveau par `SessionLegacy.event(type, data)` au décodage.

## 3. Publication

`Bus.publish(definition, data, options)` :

1. construit le payload (id, date, location) ;
2. si l'événement est durable :
   - prend un **verrou par agrégat** (`KeyedMutex`) ;
   - ouvre une transaction SQLite immédiate ;
   - lit la dernière séquence ;
   - exécute les **projecteurs** enregistrés pour ce type/version ;
   - exécute le hook `commit(seq)` optionnel (écriture locale atomique) ;
   - met à jour `event_sequence` ;
   - insère la ligne `event` si la persistance est activée ;
   - après commit, notifie les abonnés durables et réveille les lecteurs de log ;
3. si l'événement est éphémère : route, puis notifie immédiatement.

### Idempotence et rejeu

- `publishAll` publie plusieurs événements dans l'ordre, avec la même sémantique.
- `replay(event, options)` réinjecte un événement sérialisé : il vérifie que l'id, le type, la date et le payload correspondent à la ligne stockée ; une divergence est un defect (`Replay diverged`).
- Un événement déjà présent avec le même id au même endroit est accepté comme idempotent ; un id réutilisé ailleurs est un defect.
- `strictOwner` vérifie que le rejeu appartient au même propriétaire (utilisé pour les sous-agents).

## 4. Projections

Un **projecteur** est une fonction enregistrée par `Bus.project(definition, projector)`. Il s'exécute **dans la transaction** de l'événement durable. Si le projecteur échoue, la transaction est annulée, l'événement n'est pas publié et l'erreur remonte.

C'est le mécanisme central de l'event sourcing OpenCode :

- `session.created` projette une ligne `session` ;
- `session.inbox.enqueued` projette une ligne `session_inbox` ;
- `session.inbox.delivered` consomme l'inbox et insère le message visible ;
- `session.tool.success` met à jour la partie d'outil ;
- `session.compaction.ended` réécrit l'historique compacté.

Les projecteurs sont enregistrés par les modules propriétaires (session, worktree, etc.), pas par le bus lui-même.

## 5. Abonnement live

```ts
bus.subscribe()                       // tous les événements
bus.subscribe(SessionEvent.Created)   // un type
bus.subscribe([A, B, C])              // plusieurs types
```

Caractéristiques :

- **volatile** : rien avant l'abonnement, rien à travers une déconnexion ;
- **filtré par Location** : si un service `Location` est ambiant, seuls les événements de cette Location et les événements globaux sont délivrés ;
- les événements de session sans Location explicite sont routés vers la Location du propriétaire, résolue au moment de la publication ;
- `session.moved` est délivré à l'ancienne **et** à la nouvelle Location, sans modifier l'événement ;
- les abonnés typés peuvent publier des événements de suivi ; les abonnés live reçoivent l'événement courant d'abord.

`bus.listen(listener)` est l'ancienne API (dépréciée) ; elle reste pour la compatibilité interne.

## 6. Log durable

```ts
bus.log({ aggregateID, after?, follow? })
```

- lit les événements durables de l'agrégat dans l'ordre des séquences ;
- `after` est **exclusif** ;
- `follow: false` termine à la fin du log ;
- `follow: true` rejoue puis bascule en live ;
- émet un marqueur `log.synced` (`EventLog.Synced`) au watermark capturé.

Ce flux est exposé par l'API :

- `GET /api/event` : flux global (SSE) ;
- `GET /api/session/:sessionID/log?after=...&follow=...` : journal d'une session, filtré aux événements durables de session.

Le client peut donc :

1. charger l'état courant via les endpoints de lecture ;
2. s'abonner au journal avec le dernier `seq` connu ;
3. recevoir les événements manquants puis le direct ;
4. utiliser `log.synced` pour savoir quand le replay est fini.

## 7. Routage et ownership

`Bus` maintient une table mémoire `sessions: SessionID → Location.Ref` :

- mise à jour après le commit de `session.created`, `session.moved`, `session.forked`, `session.deleted` ;
- utilisée pour router les événements qui n'ont pas de `location` explicite ;
- purgée à la suppression de l'agrégat (`bus.remove`).

Le bus ne fait **pas** d'ordonnancement global entre agrégats : chaque agrégat a son propre ordre. Les consommateurs qui ont besoin d'un ordre cross-agrégat doivent utiliser les projections ou un timestamp.

## 8. Persistance

`Bus.configured({ persist })` :

- `persist: true` conserve les payloads dans la table `event` pour le replay historique ;
- `persist: false` ne conserve que `event_sequence` (le curseur) et les projections, ce qui réduit la taille ;
- le serveur passe `options.events?.persist` ;
- en test, on peut désactiver la persistance tout en gardant l'ordre.

La table `event` contient `id`, `aggregate_id`, `seq`, `created`, `type`, `data` (JSON). La table `event_sequence` contient `aggregate_id`, `seq`, `owner_id`.

## 9. Catégories d'événements

### Session (durables)

Création, sélection d'agent/modèle, déplacement, renommage, métadonnées, permissions, vue, archivage, suppression, fork, inbox (enqueued/delivered/cancelled/delivery.changed), exécution (started/succeeded/failed/interrupted), instructions, synthetic, skill, shell (started/ended), steps et stream, texte/raisonnement, outils (input, called, durable, progress, success, failed), retry, compaction (started/delta/ended/failed), revert (staged/cleared/committed), usage.

### Session (éphémères)

`session.status`, `session.idle`, `session.error`, `session.deleted` (certaines variantes), `session.updated`, etc. Voir `packages/schema/src/session-event.ts` et `session-status-event.ts`.

### Serveur / global

`server.connected`, `global.disposed`, `location.shutdown`, `installation.update-available`, `installation.updated`.

### Domaines

`mcp.tools.changed`, `mcp.resources.changed`, `mcp.status.changed`, `vcs.branch.updated`, `worktree.ready`, `worktree.failed`, `workspace.ready`, `workspace.failed`, `workspace.status`, `config.updated`, `model.updated`, `agent.updated`, `skill.updated`, `plugin.updated`, `integration.updated`, etc.

La liste exhaustive est en annexe (`09-annexes/evenements.md`).

## 10. SSE : du bus au client

Le serveur expose `GET /api/event` comme un flux SSE. `packages/server/src/event-feed.ts` :

- s'abonne au bus (live) ;
- sérialise chaque événement en JSON ;
- écrit `event: <type>` + `data: <json>` ;
- envoie un keepalive toutes les 15 s ;
- ferme proprement à la déconnexion ;
- peut rejouer un journal si le client fournit un curseur (selon l'endpoint).

Le client (`packages/client/src/solid/connection.ts`) :

- attend `server.connected` comme poignée de main ;
- regroupe les événements par lots (10-16 ms) ;
- surveille l'inactivité (45 s) ;
- se reconnecte avec un délai de 1 s ;
- invalide les lectures en cache à la reconnexion et déclenche un `resync`.

## 11. Invariants

1. **Un fait, un événement** : ne pas dupliquer un état dérivable.
2. **Projecteur dans la transaction** : jamais d'écriture de projection après le commit.
3. **Séquence par agrégat** : ne pas supposer un ordre global.
4. **Replay idempotent** : un événement rejoué doit être identique ou échouer explicitement.
5. **Pas de logique métier dans le bus** : il transporte, ordonne, persiste et projette ; les décisions sont dans les services.
6. **Le log n'est pas un bus de commandes** : il décrit ce qui s'est passé, pas ce qu'il faut faire.

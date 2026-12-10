# 04 — Sessions

## 1. Définition

Une **session** Harsnake est une conversation durable entre un client ACP et un agent. Elle survit :

- à la déconnexion du client ;
- au redémarrage du process ;
- à un crash (`SIGKILL`, OOM) ;
- au changement de modèle ou d'agent.

Une session est identifiée par `ses_...` (ULID descendant), utilisé directement comme `sessionId` ACP.

## 2. Cycle de vie

```text
created ──► idle ──► busy ──► idle
                │       │
                │       ├── compacting ──► idle
                │       ├── waiting_permission ──► busy
                │       └── interrupted ──► idle
                │
                ├── archived
                ├── deleted
                └── closed (attachement ACP)
```

### États

| État | Sens |
| --- | --- |
| `idle` | aucun turn actif, aucun claim |
| `busy` | turn actif ou claim non terminal |
| `compacting` | compaction en cours |
| `waiting_permission` | un outil attend une réponse |
| `interrupted` | turn interrompu, reprise possible |
| `archived` | masquée des listes |
| `closed` | plus attachée à un client ACP |
| `deleted` | supprimée (tombstone) |

`closed` et `archived` sont des métadonnées, pas des états exclusifs.

## 3. Modèle de données

### Session.Info

```ts
{
  id: SessionID
  slug: string
  version: string
  projectID: ProjectID
  parentID?: SessionID
  forkSessionID?: SessionID
  forkBoundary?: ForkBoundary
  location: { directory: AbsolutePath; workspaceID?: WorkspaceID }
  subpath?: string
  title: string
  agent?: AgentID
  model?: Model.Ref
  metadata: Record<string, unknown>
  permissions: Permission.Ruleset
  time: {
    created: number
    updated: number
    archived?: number
    idle?: number
    viewed?: number
  }
  revert?: Revert
  usage: Usage
  outcome?: "succeeded" | "failed" | "cancelled"
}
```

### Message

```ts
{
  id: SessionMessage.ID
  sessionID: SessionID
  type: "user" | "assistant" | "system" | "synthetic" | "skill" | "shell" | "compaction" | "idle"
  seq: number
  time: { created: number; updated: number }
  data: ...
}
```

### Part

```ts
{
  messageID: SessionMessage.ID
  sessionID: SessionID
  ordinal: number
  type: "text" | "reasoning" | "tool" | "file" | "patch" | "compaction"
  callID?: string
  data: ...
}
```

### Inbox

```ts
{
  id: SessionMessage.ID
  sessionID: SessionID
  type: "user" | "synthetic" | "compaction" | "move"
  payload: ...
  delivery: "steer" | "queue"
  wakeOnRestart: boolean
  enqueuedSeq: number
  timeCreated: number
}
```

## 4. Création

`session/new` :

1. valide `cwd` (absolu, existant, répertoire, accessible) ;
2. canonise (`realpath`) ;
3. crée un projet Core si nécessaire ;
4. choisit l'agent par défaut (`build`) ;
5. choisit le modèle par défaut du profil ;
6. génère `ses_...`, slug, version ;
7. publie `session.created` ;
8. projette la ligne `session_v2` ;
9. enregistre le routage du bus ;
10. retourne `sessionId` et `configOptions`.

### Titre initial

- dérivé du premier prompt (première ligne, tronquée à 60 caractères) ;
- pas d'appel modèle ;
- si le prompt est vide, `"New session"`.

## 5. Admission d'un prompt

`session/prompt` :

1. vérifie que la session est attachée et non supprimée ;
2. vérifie `cwd` ;
3. convertit les content blocks ;
4. valide les fichiers/ressources ;
5. applique les permissions de lecture ;
6. crée un `SessionInbox.Info` (`type: "user"`, `delivery: "steer"`) ;
7. publie `session.inbox.enqueued` et écrit `session_inbox` dans la même transaction ;
8. réveille `SessionExecution` ;
9. retourne un handle au turn.

Un prompt accepté est **durable** avant tout appel modèle.

### Delivery

- `steer` (défaut) : inséré au prochain point sûr, peut orienter le step courant ;
- `queue` : attend la fin du turn courant.

### Contenu

| Contenu ACP | Conversion |
| --- | --- |
| `text` | texte utilisateur |
| `image` | fichier média attaché (si supporté) |
| `resource_link` | référence fichier/URL |
| `resource` (texte) | contenu inline borné |
| `resource` (blob) | média attaché |

Les gros contenus sont stockés dans le blob store ou le tool output store ; le message ne garde qu'une référence.

## 6. Exécution

Le runner Core (`SessionExecution` + `SessionRunnerLLM`) :

1. prend le prochain élément d'inbox ;
2. écrit un **claim** (`time_suspended`) dans la transaction de `session.execution.started` ;
3. draine les steps ;
4. publie les événements ;
5. termine par `succeeded`, `failed` ou `interrupted` ;
6. libère le claim sauf si l'interruption est un shutdown.

### Claim

- `time_suspended` non nul + pas de terminal = session à reprendre ;
- `resume_attempts` compte les reprises ;
- le claim n'est pas un verrou distribué ;
- un seul process possède la base.

## 7. Reprise après crash

Au démarrage :

1. `SessionRestart` cherche les claims non terminaux ;
2. reprend chaque session (`continued: true`) ;
3. répare les tool calls sans résultat (`settleStaleToolCalls`) ;
4. répare les compactions non terminées ;
5. reprend les sous-agents via leur job parent.

### Garanties

- un prompt admis n'est pas perdu ;
- un outil non idempotent n'est pas rejoué automatiquement ;
- un outil idempotent peut être rejoué ;
- un message partiel est marqué interrompu, pas presenté comme complet.

## 8. Messages et parties

- Chaque message a un `seq` strictement croissant par session.
- Chaque partie a un `ordinal` stable.
- Les deltas sont éphémères ; les événements `started`/`ended` sont durables.
- Une partie non terminale au démarrage est réparée.
- Les messages `synthetic` sont injectés par le système (résultat de shell, sous-agent, notification).
- Les messages `compaction` marquent un checkpoint.
- Les messages `idle` marquent la fin d'un turn.

## 9. Fork

`session/fork` :

- copie les messages jusqu'à un point stable ;
- copie les parties ;
- ne copie pas les jobs en cours ;
- ne copie pas les permissions `always` (elles restent globales) ;
- crée `fork_session_id` et `fork_boundary` ;
- publie `session.forked`.

### Point de fork

- par défaut : dernier message assistant stable ;
- un `messageID` peut être fourni ;
- un fork sur un message en cours est refusé.

## 10. Load / Resume

### `session/load`

- recharge la session ;
- rejoue l'historique (borné) ;
- rattache MCP ;
- ne relance pas de turn.

### `session/resume`

- recharge sans replay ;
- rattache MCP ;
- ne relance pas de turn.

### Vérification du cwd

- `cwd` doit correspondre à `session.location.directory` ;
- si la session a été déplacée dans un worktree, le projet doit correspondre ;
- sinon `CWD_MISMATCH`.

## 11. Close / Delete

### Close

- détache l'attachement ACP ;
- détache MCP ;
- libère l'Instance si plus aucune session ;
- la session reste en base.

### Delete

- supprime messages, parties, inbox, permissions, usage ;
- supprime les tool outputs orphelins ;
- supprime le journal d'événements de la session ;
- publie `session.deleted`.

## 12. Archivage

- `session/archive` (interne, pas ACP v1) ;
- masque des listes ;
- ne supprime rien ;
- `session/unarchive` restaure.

## 13. Statut et idle

- `session.status` : état agrégé pour l'UI (éphémère) ;
- `session.idle` : fin de turn (éphémère) ;
- un client qui se reconnecte reconstruit l'état depuis les projections et le journal.

## 14. Usage

Chaque step enregistre :

- tokens entrée/sortie/raisonnement/cache ;
- coût estimé ;
- modèle et provider.

Agrégats :

- session (`cost`, `tokens_*`) ;
- turn (`usage` dans la réponse ACP) ;
- ledger par section (system/tools/history/tool outputs).

## 15. Sous-agents

Une session enfant :

- `parentID` renseigné ;
- agent `explore` ou `general` ;
- modèle éventuellement différent ;
- job `subagent` ;
- résultat injecté dans le parent (`session.synthetic`) ;
- profondeur limitée (défaut 2) ;
- pas de `question` ;
- budget tokens propre.

## 16. Concurrence

- un seul turn actif par session ;
- plusieurs sessions en parallèle ;
- l'ordre des événements d'une session est préservé ;
- un `cancel` n'affecte que la session ciblée ;
- un fork ne partage pas l'exécution.

## 17. Rétention

- sessions : illimitées par défaut ;
- messages : illimités ;
- tool outputs : 7 jours ou 1 Gio (config) ;
- événements : 30 jours ou 1 Gio ;
- blobs : supprimés quand plus référencés ;
- logs : 7 jours.

## 18. Critères d'acceptation

1. Un prompt accepté survit à un `kill -9`.
2. Une session reprise ne duplique pas un outil non idempotent.
3. `session/load` rejoue l'historique sans relancer le turn.
4. `session/fork` crée une session indépendante.
5. `session/delete` ne laisse pas de lignes orphelines.
6. Un `cwd` invalide est refusé avant toute écriture.
7. Deux prompts simultanés sur une session sont sérialisés.
8. Deux sessions sur des `cwd` différents ne partagent pas leur Instance.
9. Un message partiel est marqué interrompu.
10. L'usage est imputé à la bonne session.

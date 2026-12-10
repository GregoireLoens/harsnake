# Jobs et automatisations

## 1. Jobs durables

`packages/core/src/job.ts` expose `@opencode/Job`. Un job est une tâche **durable**, rattachée à une session, qui peut survivre à la fin d'un step et à un redémarrage.

### Types

`Job.Kind` :

| Kind | Charge utile | Usage |
| --- | --- | --- |
| `shell` | `shellID`, `command` | commande lancée par la session |
| `subagent` | `childSessionID`, `agent`, `description` | délégation à une session enfant |
| `image` | `path`, `model` | génération d'image |
| `video` | `path` | génération de vidéo |
| `codemode` | — | script Code Mode durable |

Statuts : `running`, `completed`, `error`, `cancelled`.

### API

| Méthode | Rôle |
| --- | --- |
| `start` | crée une génération de job |
| `wait` / `block` | attend la fin |
| `background` | détache le job du step courant |
| `cancel` / `cancelSession` | annule |
| `completeBackground` | réveille le parent avec le résultat |
| `isCancelled` | distingue annulation explicite et shutdown |

### Persistance et reprise

- table `job` ;
- `job/recovery.ts` reconstruit les jobs après redémarrage ;
- `COMPLETED_LIMIT = 25` : seuls les 25 jobs terminés les plus récents sont conservés ;
- `job/list.ts` projette les vues background ;
- un job `running` au démarrage est repris ou marqué `error` selon son type.

### Événement

`experimental.job.updated` (éphémère) publie l'état d'un job. L'API expérimentale expose :

```text
GET  /api/experimental/job
POST /api/experimental/job/:id/cancel
```

### Annulation

- `cancel` arrête un job précis ;
- `cancelSession` arrête tous les jobs d'une session ;
- l'interruption d'une session interrompt ses jobs possédés ;
- un job `subagent` possède ses enfants (`stop-tree.ts`).

Un job annulé ne doit pas produire de résultat partiel présenté comme complet.

## 2. Automatisations

`packages/core/src/automation.ts` expose `@opencode/Automation`. Une automatisation déclenche une action selon un trigger.

### Triggers

| Type | Exemple | Sémantique |
| --- | --- | --- |
| `at` | `"2026-10-27T09:00"`, `"in 10 minutes"` | exécution unique |
| `every` | `"5 minutes"` | intervalle |
| `cron` | `"0 9 * * 1-5"` | cron classique |
| `event` | `{ server, event, args? }` | événement poussé par un serveur MCP |

Chaque trigger accepte un fuseau `tz` (défaut : config `timezone`, puis fuseau local du serveur).

### Actions

| Type | Rôle |
| --- | --- |
| `prompt` | envoie un prompt à une session existante ou à un sous-agent |
| `code` | exécute un programme Code Mode confiné, sans modèle ni `fetch` |
| `shell` | exécute une commande fixe |

`PromptAction.to` :

- `{ session }` : session existante ;
- `{ subagent, model? }` : nouvelle session enfant à chaque run (`runSessionID`).

`CodeAction` :

- reçoit `input = { state, now, runs, args, event? }` ;
- retourne `null` ou `{ state?, done?, send? }` ;
- les outils appelés statiquement (`tools.<path>(...)`) sont extraits de l'AST et autorisés à la création ;
- pas d'accès réseau (`fetch` interdit).

### Scheduler

- lease SQLite `automation:leader`, TTL **60 s** (renouvelé toutes les 20 s) ;
- `RUN_CONCURRENCY = 4` ;
- `MAX_SLEEP = 30 s` : le scheduler se réveille au moins toutes les 30 s ;
- `LEADER_TTL = 2 * MAX_SLEEP` ;
- un échec du scheduler est loggé puis réessayé après `MAX_SLEEP` ;
- un « doorbell » réveille le scheduler quand une automatisation est créée ou reprise.

Le lease évite que deux serveurs exécutent la même automatisation ; il ne garantit pas l'exactly-once en cas de partition.

### Auteur et permissions

`automation/author.ts` résout l'auteur :

- l'automatisation agit avec les permissions de son créateur ;
- une policy peut refuser un provider/outil ;
- une action `shell` est soumise à `shell` ;
- une action `prompt` respecte les permissions de la session cible.

### Persistance

Table `automation` : id, trigger, action, statut, auteur, dates, état (`state`), compteur de runs.

### API

```text
GET    /api/experimental/automation
POST   /api/experimental/automation
GET    /api/experimental/automation/:automationID
PATCH  /api/experimental/automation/:automationID
DELETE /api/experimental/automation/:automationID
POST   /api/experimental/automation/:automationID/pause
POST   /api/experimental/automation/:automationID/resume
POST   /api/experimental/automation/:automationID/run
```

Outil modèle : namespace `automation` (`create`, `list`, `pause`, `resume`, `delete`).

### UI

L'app web a une route `/automations` et un modèle dédié (`src/automations/`). La TUI n'expose pas d'écran complet ; les automatisations se gèrent via l'app ou l'API.

## 3. Cas d'usage

- **Revue quotidienne** : prompt cron chaque matin sur une session de projet.
- **Veille** : trigger `event` sur un serveur MCP qui pousse un changement.
- **Nettoyage** : action `shell` planifiée.
- **Pipeline** : action `code` qui lit un état, appelle des outils et renvoie un prompt seulement si nécessaire.

## 4. Sécurité

1. Une automatisation est du code/des commandes qui s'exécutent sans supervision : elle doit être créée explicitement.
2. Les actions `shell` et `code` doivent être revues avant activation.
3. Un trigger `event` dépend d'un serveur MCP : un serveur compromis peut déclencher du travail.
4. Le lease n'est pas une barrière de sécurité.
5. Les runs sont tracés comme jobs et doivent rester auditables.

## 5. Fichiers de référence

- `packages/core/src/job.ts`, `job/list.ts`, `job/recovery.ts`, `job/sql.ts`.
- `packages/core/src/automation.ts`, `automation/author.ts`, `automation/code.ts`, `automation/event.ts`, `automation/shell.ts`, `automation/sql.ts`.
- `packages/schema/src/job.ts`, `automation.ts`.
- `packages/protocol/src/groups/job.ts`, `automation.ts`.
- `specs/v2/push.md` (triggers événementiels).

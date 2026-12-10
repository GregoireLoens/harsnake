# Flux : une session de bout en bout

## 1. Vue d'ensemble

```text
Client (TUI/web/CLI)
  │ prompt
  ▼
POST /api/session/:id/prompt
  │ Authorization → Location → Session
  ▼
Session.prompt
  │ validation, permissions
  │ session.inbox.enqueued + projection (transaction)
  ▼
SessionExecution.wake
  │ doorbell
  ▼
SessionRunCoordinator
  │ un fiber par session
  ▼
SessionRunner.drain
  │ claim write-ahead + session.execution.started
  ▼
SessionStep
  │ AI.stream(provider)
  ▼
Provider (HTTP/WS)
  │ deltas
  ▼
Bus / projections / SSE
  │
  ▼
Client (rendu incrémental)
```

## 2. Entrée du prompt

1. Le client envoie un prompt avec texte, fichiers, agents, skills, `delivery`.
2. Le middleware `SessionLocationMiddleware` résout la session et sa Location.
3. `Session.prompt` :
   - vérifie que la session n'est pas archivée/supprimée ;
   - résout les fichiers et applique `read`/`external_directory` ;
   - vérifie les agents autorisés ;
   - prépare un `SessionInbox.Info` ;
   - publie `session.inbox.enqueued` et écrit `session_inbox` dans la même transaction ;
   - réveille l'exécution ;
   - retourne un handle.

Si le client se déconnecte après l'admission, le prompt reste durable.

## 3. Drain

`SessionExecution.wake` sonne le doorbell du coordinateur. Si la session est idle, un fiber de drain démarre.

`SessionRunner.drain` :

1. vérifie s'il y a du travail admissible (`SessionInbox.boundary`) ;
2. attend l'activation des plugins ;
3. répare les compactions/tool calls stale ;
4. exécute un ou plusieurs steps ;
5. insère les prompts selon leur point de livraison ;
6. publie le terminal.

Le claim est écrit **avant** le premier token, dans la transaction de `session.execution.started`.

## 4. Un step

1. snapshot initial des fichiers ;
2. `SessionModelRequest` : messages, tools, options ;
3. `session.step.started` ;
4. `AI.stream` :
   - requête HTTP/WS vers le provider ;
   - frames SSE/event stream ;
   - événements `text.*`, `reasoning.*`, `tool-input.*` ;
5. fin du stream : `tool-call` ;
6. outils exécutés (permissions, hooks, résultats) ;
7. snapshot final + diffs ;
8. usage enregistré ;
9. `session.step.ended`.

## 5. Projection et diffusion

Chaque événement durable est projeté dans la même transaction :

- `session.text.delta` → ajoute à la partie texte ;
- `session.tool.success` → met à jour la partie outil ;
- `session.usage.recorded` → incrémente les compteurs ;
- `session.step.ended` → clôt le step.

Le bus diffuse ensuite aux abonnés live, et `EventFeed` écrit les événements SSE. Le client :

- applique les deltas à son store ;
- invalide les lectures nécessaires ;
- affiche l'état.

## 6. Fin de turn

Quand il n'y a plus de travail :

- `session.execution.succeeded` (ou `failed`/`interrupted`) ;
- le claim est libéré (sauf shutdown) ;
- la session passe idle ;
- `session.idle` est publié ;
- une notification push peut partir (`turn`).

## 7. Interruption

### Utilisateur

`POST /api/session/:id/interrupt` :

- le coordinateur marque `stopping` avec raison `user` ;
- les outils coopératifs sont annulés ;
- les autres ont 5 s ;
- `session.execution.interrupted` ;
- claim libéré.

### Shutdown

- raison `shutdown` ;
- claim **conservé** ;
- l'UI voit la session interrompue ;
- au redémarrage, `SessionRestart` reprend.

### Crash

- pas de terminal ;
- claim conservé ;
- reprise au démarrage ;
- `resume_attempts` incrémenté.

## 8. Reconnexion client

1. le client détecte la coupure (watchdog 45 s) ;
2. il se reconnecte après 1 s ;
3. il attend `server.connected` ;
4. il invalide ses caches ;
5. il recharge l'état des sessions visibles ;
6. il reprend le flux SSE.

Le client ne rejoue pas le prompt : l'inbox et le journal sont la source.

## 9. Reprise après crash

1. `SessionRestart` lit les claims `time_suspended` non terminaux ;
2. il reprend chaque session interrompue (`continued: true`) ;
3. le runner repart du dernier step stable ;
4. les outils non terminaux sont réparés (`settleStaleToolCalls`) ;
5. les compactions non terminées sont réparées ;
6. les sous-agents sont repris par leur job parent.

## 10. Sous-agent

1. le modèle appelle `subagent` ;
2. une session enfant est créée ;
3. un job `subagent` est enregistré ;
4. le sous-agent draine ses propres steps ;
5. son résultat est injecté dans le parent (`session.synthetic`) ;
6. le parent reprend.

## 11. Points d'observation

- `GET /api/session/:id` : métadonnées et état ;
- `GET /api/session/:id/message` : messages ;
- `GET /api/session/:id/inbox` : travail admis ;
- `GET /api/session/:id/log?after=...` : journal ;
- `GET /api/event` : flux live ;
- logs structurés (`sessionID`, `messageID`, `callID`) ;
- `session.status`/`session.idle` pour l'UI.

## 12. Invariants du flux

1. Un prompt accepté est durable avant d'être visible.
2. Un seul drain par session.
3. Un claim par turn.
4. Un step = un stream.
5. Une projection est atomique avec son événement.
6. Un client peut toujours reconstruire l'état depuis les lectures + le journal.
7. Une interruption `shutdown` ne perd pas le turn.
